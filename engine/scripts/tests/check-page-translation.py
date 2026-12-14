import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

engine = Path(__file__).resolve().parents[2]
literal = (engine / "ararat/ararat_translation_script.inc").read_text().strip()
assert literal.startswith('uR"JS(') and literal.endswith(')JS"')
install = literal[len('uR"JS('):-len(')JS"')]
chrome = os.environ.get("CHROME", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
fixture = """<!doctype html><html lang="en"><meta charset="utf-8"><body>
<article><p id="sentence">Open <a href="#details">the link</a> now.</p>
<input value="typed"><div contenteditable>editor</div><span translate="no">excluded</span>
<span hidden>hidden</span><div style="height:0;overflow:hidden"><p>clipped</p></div><code>source code</code><iframe srcdoc="<b>frame</b>"></iframe>
<p id="news">old news</p><p id="race">before</p><div style="height:2500px"></div><p id="details">below</p>
</article><script>
(async () => {
  const check = (condition, message) => { if (!condition) throw Error(message); };
  const flush = () => new Promise(resolve => setTimeout(resolve, 25));
  const article = document.querySelector('article');
  const input = document.querySelector('input');
  const link = document.querySelector('a');
  const original = article.innerHTML;
  let clicks = 0;
  link.addEventListener('click', e => { clicks++; e.preventDefault(); });
  input.focus(); input.setSelectionRange(1,3);
  check(INSTALL('first','en'), 'installation failed');
  const session = globalThis.araratTranslation;
  const first = session.take();
  check(first.map(r => r.text.trim()).join('|') === 'Open|the link|now.|old news|before', 'initial batch');
  for (const r of first.reverse()) {
    check(session.apply(r.id,'translated'), 'first apply');
    check(!session.apply(r.id,'duplicate'), 'duplicate');
  }
  link.click();
  check(clicks === 1 && link.textContent === 'translated', 'link');
  await flush();
  check(!session.take().length, 'translated text enqueued again');
  const sentence = document.querySelector('#sentence');
  sentence.translate = false;
  await flush();
  check(sentence.textContent === 'Open the link now.', 'translated paragraph opted out');
  sentence.removeAttribute('translate');
  await flush();
  for (const r of session.take()) session.apply(r.id, 'translated');
  const editor = document.createElement('div');
  editor.contentEditable = 'true';
  article.append(editor);
  editor.append(sentence);
  await flush();
  check(sentence.textContent === 'Open the link now.', 'translated paragraph moved into editor');
  article.prepend(sentence);
  editor.remove();
  await flush();
  for (const r of session.take()) session.apply(r.id, 'translated');
  session.restore();
  check(article.innerHTML === original && link === document.querySelector('a'), 'original DOM');
  check(document.activeElement === input && input.value === 'typed' &&
        input.selectionStart === 1 && input.selectionEnd === 3 && scrollY === 0, 'focus/input/scroll');
  check(!session.apply(first[0].id,'stale'), 'after restore');
  INSTALL('second','en');
  const next = globalThis.araratTranslation;
  const rows = next.take();
  const late = rows.find(r => r.text === 'before');
  document.querySelector('#race').firstChild.data = 'newer';
  check(!next.apply(late.id,'stale'), 'concurrent edit');
  const news = rows.find(r => r.text === 'old news');
  next.apply(news.id,'translated news');
  document.querySelector('#news').firstChild.data = 'publisher update';
  const extra = document.createElement('p');
  extra.textContent = 'new paragraph';
  article.prepend(extra);
  await flush();
  const updates = next.take().map(r => r.text);
  check(updates.includes('new paragraph') && updates.includes('newer') && updates.includes('publisher update'), 'mutations');
  const opted = document.createElement('p');
  opted.textContent = 'temporary';
  article.prepend(opted);
  await flush();
  const optRequest = next.take().find(r => r.text === 'temporary');
  next.apply(optRequest.id,'temporary translation');
  opted.translate = false;
  opted.firstChild.data = 'publisher replacement';
  await flush();
  check(opted.textContent === 'publisher replacement', 'opt-out preserves concurrent publisher update');
  opted.remove();
  document.querySelector('#details').scrollIntoView();
  dispatchEvent(new Event('scroll'));
  const y = scrollY;
  const below = next.take().find(r => r.text === 'below');
  check(below && next.apply(below.id,'other'), 'scroll');
  const detached = document.querySelector('#details');
  detached.remove();
  await flush();
  check(detached.textContent === 'below', 'detached node restoration');
  article.append(detached);
  scrollTo(0,y);
  next.restore();
  check(scrollY === y && document.querySelector('#news').textContent === 'publisher update' &&
        document.querySelector('#race').textContent === 'newer', 'preserve page changes');
  const long = document.createElement('p');
  const originalLong = ' sentence.'.repeat(4000) + ' '.repeat(2200);
  long.textContent = originalLong;
  article.prepend(long);
  scrollTo(0,0);
  INSTALL('third','en');
  const chunks = globalThis.araratTranslation;
  let batches = 0;
  for (let batch = chunks.take(); batch.length; batch = chunks.take()) {
    check(batch.length <= 16 && batch.every(r => r.text.length <= 2048), 'batch bounds');
    for (const r of batch.reverse()) chunks.apply(r.id,r.text.toUpperCase());
    batches++;
  }
  check(batches >= 2 && long.textContent === originalLong.toUpperCase(), 'long node order and whitespace');
  chunks.restore();
  check(long.textContent === originalLong, 'long node original');
  scrollTo(0,Math.min(4000, long.offsetHeight / 2));
  const beforeCollapse = scrollY;
  check(beforeCollapse > 0, 'long document scrolled');
  INSTALL('collapse','en');
  const collapse = globalThis.araratTranslation;
  for (let batch = collapse.take(); batch.length; batch = collapse.take()) {
    for (const r of batch) collapse.apply(r.id,'x');
  }
  collapse.restore();
  check(scrollY === beforeCollapse, 'restore offset after content shrinks');
  document.title = 'PASS';
})().catch(e => {document.title = 'FAIL ' + e.message});
</script>"""
with TemporaryDirectory() as tmp:
    directory = Path(tmp)
    page = directory / "fixture.html"
    page.write_text(fixture.replace("INSTALL", f"({install})"))
    result = subprocess.run([chrome, "--headless", "--disable-background-networking", "--no-first-run",
                             f"--user-data-dir={directory / 'profile'}", "--virtual-time-budget=2000",
                             "--dump-dom", page.as_uri()], capture_output=True, text=True, timeout=45, check=True)
    title = result.stdout.partition("<title>")[2].partition("</title>")[0]
    assert title == "PASS", title
    print("PASS: page translation DOM, restore, mutations and scroll")
