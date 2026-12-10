#!/bin/bash
set -eu
if [[ $# != 1 || ! -x "$1" ]]; then
  echo "Usage: $0 /path/to/Ararat.app/Contents/MacOS/Ararat" >&2
  exit 2
fi
routable_default() {
  /sbin/route -n get "$1" default 2>/dev/null | awk '
    $1 == "gateway:" { gateway = $2 }
    $1 == "interface:" { interface = $2 }
    END { exit !(interface != "" && (interface !~ /^utun/ || (gateway != "" && gateway !~ /^fe80:/))) }'
}
if routable_default -inet || routable_default -inet6; then
  echo "Disconnect the guest network before running the translation screen check." >&2
  exit 2
fi
work=$(mktemp -d "${TMPDIR:?}/ararat-translation.XXXXXX")
export ARARAT_TRANSLATION_PRIVATE_MARKER="AraratPrivate$(uuidgen)"
"$1" --ararat-screen=translation --use-mock-keychain --user-data-dir="$work/profile" \
  --ararat-db="$work/workspace.sqlite" >"$work/result.log" || { cat "$work/result.log"; exit 1; }
/usr/bin/ruby -rjson -rfind - "$work" <<'RUBY'
root = ARGV.fetch(0)
result = File.readlines(File.join(root, 'result.log')).map { |line| JSON.parse(line) rescue nil }.find { |r| r.is_a?(Hash) && r['screen'] == 'translation' }
abort 'Missing successful translation screen result' unless result && result['ok'] && result['private_rules_unchanged']
profile = File.join(root, 'profile')
db = File.join(root, 'workspace.sqlite')
abort 'Missing scratch browser data' unless File.directory?(profile) && File.size?(db)
marker = ENV.fetch('ARARAT_TRANSLATION_PRIVATE_MARKER')
needles = [marker.b, marker.encode('UTF-16LE').b, marker.encode('UTF-16BE').b]
Find.find(profile, *Dir.glob(db + '*'), ignore_error: false) do |path|
  next if File.symlink?(path) || !File.file?(path)
  File.open(path, 'rb') do |file|
    tail = ''.b
    while (chunk = file.read(65536))
      data = tail + chunk
      abort "Private URL persisted in #{path}" if needles.any? { |needle| data.include?(needle) }
      tail = data.byteslice(-[data.size, needles.map(&:size).max].min..-1)
    end
  end
end
puts JSON.generate(result.merge('private_storage_clean' => true))
RUBY
