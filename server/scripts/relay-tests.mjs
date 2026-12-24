export function relayTests(list, prefix, excluded) {
  const names = new Set();
  for (const line of list.split(/\r?\n/)) {
    if (!line || /^\d+ tests?, \d+ benchmarks?$/.test(line)) continue;
    if (!line.endsWith(": test")) throw new Error(`Unexpected Rust test listing: ${line}`);
    names.add(line.slice(0, -6));
  }
  for (const [name, reason] of Object.entries(excluded)) {
    if (!reason.trim()) throw new Error(`Missing exclusion reason for ${name}`);
    if (!names.delete(name)) throw new Error(`Missing ignored test: ${name}`);
  }
  const unknown = [...names].filter(name => !name.startsWith(prefix));
  if (unknown.length) throw new Error(`Unclassified ignored tests: ${unknown.join(", ")}`);
  if (!names.size) throw new Error(`No relay tests under ${prefix}`);
  return [...names].sort();
}

export function requireOnePass(test, output) {
  if (!/^test result: ok\. 1 passed; 0 failed;/m.test(output))
    throw new Error(`Expected one passing Rust test for --exact ${test}`);
}
