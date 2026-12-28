// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_player.html.
// Changes: only the legacy keys of an HLS URL; a video element and its keys for every
// load, which the browser numbers along with the sessions; silence is a tiny volume,
// because WebKit does not play a muted element in a page that is not shown; one call
// from the browser at a time lasts until the element can play or is unloaded, because
// WebKit otherwise runs the page at the priority of background work and gives up on a
// segment after 10 seconds; the browser hears of a pause or a start that it did not
// ask for, and the number of a key error.
R"HTML(<!doctype html>
<meta charset="utf-8">
<script>
'use strict';
const inaudible = 1e-9;
const post = (message) =>
    webkit.messageHandlers.ararat.postMessage(JSON.stringify(message));
const encode = (data) => {
  let text = '';
  for (const byte of new Uint8Array(data)) {
    text += String.fromCharCode(byte);
  }
  return btoa(text);
};
const decode = (text) =>
    Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));

let video;
let send;
let seeks = [];
let wanted = false;
let volume = 1;
let muted = false;
let endWait;
const keysOfCdms = new Map();
const sessions = new Map();

const applyVolume = () => {
  if (video) {
    video.volume = muted ? inaudible : Math.max(volume, inaudible);
  }
};

const close = (id) => {
  const known = sessions.get(id);
  sessions.delete(id);
  known?.session.close();
};

const waitUntilPlayable = () => {
  if (endWait || !video || video.error ||
      video.readyState >= HTMLMediaElement.HAVE_FUTURE_DATA) {
    return undefined;
  }
  return new Promise((resolve) => {
    const types = ['canplay', 'error', 'emptied'];
    const element = video;
    const end = () => {
      if (endWait === end) {
        endWait = undefined;
      }
      types.forEach((type) => element.removeEventListener(type, end));
      resolve();
    };
    endWait = end;
    types.forEach((type) => element.addEventListener(type, end));
  });
};

const unload = () => {
  endWait?.();
  wanted = false;
  if (video) {
    video.pause();
    video.removeAttribute('src');
    video.load();
    video = undefined;
  }
};

const makeVideo = (generation) => {
  const element = document.createElement('video');
  const pending = [];
  send = (message) => post({...message, generation});
  const report = send;
  const state = () => {
    const enough = element.readyState >= HTMLMediaElement.HAVE_FUTURE_DATA;
    const moving =
        enough && !element.paused && !element.ended && !element.seeking;
    report({
      op: 'state',
      time: element.currentTime,
      rate: moving ? element.playbackRate : 0,
      enough,
      ...(Number.isFinite(element.duration) && {duration: element.duration}),
    });
  };
  for (const type of ['loadedmetadata', 'durationchange', 'canplay', 'playing',
                      'pause', 'waiting', 'ratechange', 'seeked',
                      'timeupdate']) {
    element.addEventListener(type, state);
  }
  element.addEventListener('seeked', () => {
    for (const seq of pending.splice(0)) {
      report({op: 'reply', seq, ok: true});
    }
  });
  element.addEventListener('pause', () => {
    if (wanted && element.paused && !element.ended) {
      report({op: 'paused'});
    }
  });
  element.addEventListener('play', () => {
    if (!wanted && !element.paused) {
      report({op: 'resumed'});
    }
  });
  element.addEventListener('ended', () => {
    state();
    report({op: 'ended'});
  });
  element.addEventListener('error', () => report({op: 'error'}));
  element.addEventListener('webkitneedkey', (event) => {
    report({op: 'needkey', data: encode(event.initData)});
  });
  seeks = pending;
  return element;
};

const operations = {
  load(message) {
    [...sessions.keys()].forEach(close);
    keysOfCdms.clear();
    unload();
    video = makeVideo(message.generation);
    muted = message.muted;
    volume = 1;
    applyVolume();
    video.preload = 'auto';
    video.src = message.url;
  },
  stop: unload,
  rate({rate}) {
    wanted = rate !== 0;
    if (rate === 0) {
      video.pause();
      return;
    }
    video.defaultPlaybackRate = rate;
    video.playbackRate = rate;
    const report = send;
    video.play().catch((error) => {
      if (error.name !== 'AbortError') {
        report({op: 'error'});
      }
    });
  },
  volume(message) {
    volume = message.volume;
    applyVolume();
  },
  muted(message) {
    muted = message.muted;
    applyVolume();
  },
  seek({seq, time}) {
    seeks.push(seq);
    video.currentTime = time;
  },
  create({cdm, session: id, keySystem, type, data}) {
    let keys = keysOfCdms.get(cdm);
    if (!keys) {
      keys = new WebKitMediaKeys(keySystem);
      keysOfCdms.set(cdm, keys);
    }
    if (video.webkitKeys !== keys) {
      video.webkitSetMediaKeys(keys);
    }
    const session = keys.createSession(type, decode(data));
    const report = send;
    session.addEventListener('webkitkeymessage', (event) => {
      report({op: 'message', session: id, data: encode(event.message)});
    });
    session.addEventListener('webkitkeyadded', () => {
      report({op: 'keys', session: id, usable: true});
    });
    session.addEventListener('webkitkeyerror', () => {
      report({
        op: 'keys',
        session: id,
        usable: false,
        code: session.error?.code | 0,
        system: session.error?.systemCode | 0,
      });
    });
    sessions.set(id, {cdm, session});
  },
  update({session, data}) {
    sessions.get(session).session.update(decode(data));
  },
  close({session}) {
    close(session);
  },
  drop({cdm}) {
    for (const [id, known] of [...sessions]) {
      if (known.cdm === cdm) {
        close(id);
      }
    }
    if (video?.webkitKeys && video.webkitKeys === keysOfCdms.get(cdm)) {
      video.webkitSetMediaKeys(null);
    }
    keysOfCdms.delete(cdm);
  },
};

const receive = (json) => {
  const message = JSON.parse(json);
  let ok = true;
  try {
    operations[message.op](message);
  } catch {
    ok = false;
  }
  if ('seq' in message && (message.op !== 'seek' || !ok)) {
    post({op: 'reply', generation: message.generation, seq: message.seq, ok});
  }
  return waitUntilPlayable();
};
</script>
)HTML"
