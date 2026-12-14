uR"JS((generation, source) => {
  const previous = globalThis.araratTranslation;
  previous?.restore();
  if (!document.body || document.querySelector('meta[name="google" i][content~="notranslate" i],meta[name="google" i][value~="notranslate" i]')) return false;
  const records = new Map();
  const pending = new Set();
  const requests = new Map();
  let serial = 0;
  let dirty = true;
  const excluded = 'script,style,noscript,template,textarea,input,select,option,code,pre,[hidden],[inert],.notranslate';
  function eligible(node) {
    const el = node.parentElement;
    if (!el || !document.body?.contains(node) || !el.translate || el.isContentEditable || el.closest(excluded)) return false;
    const languageElement = el.closest('[lang]');
    const lang = languageElement !== document.documentElement && languageElement?.lang;
    if (lang && lang.split('-')[0].toLowerCase() !== source.split('-')[0].toLowerCase()) return false;
    if (getComputedStyle(el).visibility !== 'visible') return false;
    let box = el;
    while (box && getComputedStyle(box).display === 'contents') box = box.parentElement;
    return box?.checkVisibility({opacityProperty:true, contentVisibilityAuto:true});
  }
  function visit(root, fn) {
    if (root.nodeType === Node.TEXT_NODE) { fn(root); return; }
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) fn(walker.currentNode);
  }
  const clamped = new Map();
  function rememberScroll(node, positions) {
    const root = document.scrollingElement;
    for (let el = node.parentElement; el; el = el.parentElement) {
      if (positions.has(el) || (!el.scrollTop && !el.scrollLeft && !clamped.has(el) && el !== root)) continue;
      const saved = clamped.get(el);
      positions.set(el, {
        x: saved && el.scrollLeft === saved.actualX ? saved.x : el.scrollLeft,
        y: saved && el.scrollTop === saved.actualY ? saved.y : el.scrollTop
      });
    }
  }
  function resetScroll(positions) {
    for (const [el, position] of positions) {
      const {x,y} = position;
      if (el.scrollLeft !== x || el.scrollTop !== y)
        el.scrollTo({left:x,top:y,behavior:'instant'});
      if (el.scrollLeft !== x || el.scrollTop !== y)
        clamped.set(el,{x,y,actualX:el.scrollLeft,actualY:el.scrollTop});
      else clamped.delete(el);
    }
  }
  function forget(node) {
    const record = records.get(node);
    if (record) for (const id of record.ids) requests.delete(id);
    records.delete(node);
    pending.delete(node);
  }
  function changed(node) {
    const record = records.get(node);
    if (record && node.data === (record.applied ?? record.original)) return;
    forget(node);
    if (document.body?.contains(node) && node.data.trim() && node.parentElement && !node.parentElement.closest('script,style,noscript,template')) pending.add(node);
    dirty = true;
  }
  function restoreNode(node, record) {
    if (record?.applied != null && node.ownerDocument === document && node.data === record.applied)
      node.data = record.original;
  }
  const observer = new MutationObserver(mutations => {
    const positions = new Map();
    function recheck(node) {
      const record = records.get(node);
      if (record && !eligible(node)) {
        if (record.applied !== null) rememberScroll(node, positions);
        restoreNode(node, record);
        forget(node);
      }
      changed(node);
    }
    for (const m of mutations) {
      if (m.type === 'characterData') changed(m.target);
      if (m.type === 'attributes') visit(m.target, recheck);
      for (const n of m.removedNodes) {
        if (document.body?.contains(n)) continue;
        visit(n, node => {
          restoreNode(node, records.get(node));
          forget(node);
        });
      }
      for (const n of m.addedNodes) visit(n, recheck);
    }
    resetScroll(positions);
    dirty = true;
  });
  function refresh() { dirty = true; }
  visit(document.body, changed);
  observer.observe(document, {subtree:true, childList:true, characterData:true, attributes:true,
    attributeFilter:['class','style','lang','hidden','inert','translate','contenteditable']});
  addEventListener('scroll', refresh, true);
  addEventListener('resize', refresh);
  function visible(node) {
    const range = document.createRange();
    range.selectNodeContents(node);
    const r = range.getBoundingClientRect();
    let left = Math.max(0,r.left), right = Math.min(innerWidth,r.right);
    let top = Math.max(0,r.top), bottom = Math.min(innerHeight,r.bottom);
    for (let el = node.parentElement; el && right > left && bottom > top; el = el.parentElement) {
      const style = getComputedStyle(el);
      if (style.display === 'contents' || style.overflowX === 'visible' && style.overflowY === 'visible') continue;
      const clip = el.getBoundingClientRect();
      if (style.overflowX !== 'visible') { left = Math.max(left,clip.left); right = Math.min(right,clip.right); }
      if (style.overflowY !== 'visible') { top = Math.max(top,clip.top); bottom = Math.min(bottom,clip.bottom); }
    }
    return right > left && bottom > top;
  }
  function take() {
    const batch = [];
    if (!dirty) return batch;
    for (const node of pending) {
      if (!eligible(node) || !visible(node)) continue;
      let r = records.get(node);
      if (!r) {
        r = {original:node.data, applied:null, offset:0, end:node.data.trimEnd().length, pieces:[], ids:new Set()};
        records.set(node,r);
      }
      while (r.offset < r.end && batch.length < 16) {
        let end = Math.min(r.offset + 2048, r.end);
        if (end < r.end) {
          const boundary = r.original.slice(r.offset, end).search(/[。！？.!?\s][^。！？.!?\s]*$/u);
          if (boundary >= 0) end = r.offset + boundary + 1;
          else if (r.original.charCodeAt(end) >= 0xdc00 && r.original.charCodeAt(end) <= 0xdfff) --end;
        }
        const text = r.original.slice(r.offset, end);
        r.offset = end;
        const index = r.pieces.length;
        if (!text.trim()) { r.pieces.push(text); continue; }
        const id = String(++serial);
        r.pieces.push(null);
        r.ids.add(id);
        const leading = text.length - text.trimStart().length;
        const trailing = text.trimEnd().length;
        requests.set(id,{node,index,prefix:text.slice(0,leading),suffix:text.slice(trailing)});
        batch.push({id,text:text.slice(leading,trailing)});
      }
      if (r.offset === r.end) pending.delete(node);
      if (batch.length === 16) return batch;
    }
    dirty = false;
    return batch;
  }
  function apply(id, text) {
    const request = requests.get(id);
    if (!request) return false;
    const {node,index} = request;
    const r = records.get(node);
    requests.delete(id);
    r.ids.delete(id);
    if (!eligible(node) || node.data !== r.original) { forget(node); changed(node); return false; }
    r.pieces[index] = request.prefix + text + request.suffix;
    if (r.ids.size || r.offset < r.end) return false;
    r.applied = r.pieces.join('') + r.original.slice(r.end);
    const positions = new Map();
    rememberScroll(node,positions);
    node.data = r.applied;
    resetScroll(positions);
    return true;
  }
  function restore() {
    observer.disconnect();
    removeEventListener('scroll', refresh, true);
    removeEventListener('resize', refresh);
    removeEventListener('pagehide', restore);
    const positions = new Map();
    for (const [node,r] of records) if (r.applied !== null) rememberScroll(node,positions);
    for (const [node,r] of records) restoreNode(node,r);
    resetScroll(positions);
    clamped.clear();
    records.clear(); pending.clear(); requests.clear();
    delete globalThis.araratTranslation;
  }
  addEventListener('pagehide', restore, {once:true});
  globalThis.araratTranslation = {generation,take,apply,restore};
  return true;
})JS"
