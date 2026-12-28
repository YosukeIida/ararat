// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/renderer/safari_page.js.
// Changes: only "skd" key requests, and AAC audio; a session names the browser's number
// of the key request it answers, and its sessionId stays empty, as WebKit's does; the
// element's standard MediaKeys are left alone; no server certificate and no stored-value
// cleanup.
R"JS((() => {
  'use strict';
  const defineProperty = Object.defineProperty;
  const addListener = EventTarget.prototype.addEventListener;

  try {
    defineProperty(Navigator.prototype, 'vendor', {
      configurable: true,
      enumerable: true,
      get() { return 'Apple Computer, Inc.'; },
    });
  } catch (e) {}
  try {
    delete window.chrome;
  } catch (e) {}

  if (window.MediaSource && window.SourceBuffer &&
      !('ManagedMediaSource' in window)) {
    try {
      installManagedMediaSource();
    } catch (e) {}
  }

  if (!HTMLMediaElement.prototype.getStartDate) {
    defineProperty(HTMLMediaElement.prototype, 'getStartDate', {
      configurable: true,
      writable: true,
      value: function getStartDate() { return new Date(NaN); },
    });
  }
  if (!HTMLMediaElement.prototype.fastSeek) {
    defineProperty(HTMLMediaElement.prototype, 'fastSeek', {
      configurable: true,
      writable: true,
      value: function fastSeek(time) { this.currentTime = time; },
    });
  }

  if ('WebKitMediaKeys' in window || !navigator.requestMediaKeySystemAccess) {
    return;
  }

  const requestAccess = Navigator.prototype.requestMediaKeySystemAccess;

  const CONFIG = [{
    initDataTypes: ['skd'],
    audioCapabilities: [{contentType: 'audio/mp4; codecs="mp4a.40.2"'}],
  }];
  const TYPES = new Set(['', 'video/mp4', 'audio/mp4',
                         'application/vnd.apple.mpegurl',
                         'application/x-mpegurl', 'audio/mpegurl',
                         'video/mp2t']);

  const isKeySystem = (ks) =>
      typeof ks === 'string' && (ks === 'com.apple.fps' ||
                                 ks.startsWith('com.apple.fps.'));
  const domError = (name, message) => new DOMException(message, name);

  function eventHandlerProperty(proto, type, onInstall) {
    const key = Symbol(type);
    const installed = Symbol(type + ' listener');
    defineProperty(proto, 'on' + type, {
      configurable: true,
      enumerable: true,
      get() { return this[key] || null; },
      set(handler) {
        if (!this[installed]) {
          this[installed] = true;
          if (onInstall) onInstall(this);
          addListener.call(this, type, (e) => {
            if (typeof this[key] === 'function') this[key].call(this, e);
          });
        }
        this[key] = typeof handler === 'function' ? handler : null;
      },
    });
  }

  function event(type, props) {
    const e = new Event(type);
    for (const [name, value] of Object.entries(props)) {
      defineProperty(e, name, {value, enumerable: true});
    }
    return e;
  }

  function bytesOf(data) {
    if (data instanceof ArrayBuffer) return new Uint8Array(data);
    if (ArrayBuffer.isView(data)) {
      return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    }
    return null;
  }

  class WebKitMediaKeyError {
    constructor(code, systemCode) {
      defineProperty(this, 'code', {value: code, enumerable: true});
      defineProperty(this, 'systemCode', {value: systemCode, enumerable: true});
    }
  }
  const ERRORS = {MEDIA_KEYERR_UNKNOWN: 1, MEDIA_KEYERR_CLIENT: 2,
                  MEDIA_KEYERR_SERVICE: 3, MEDIA_KEYERR_OUTPUT: 4,
                  MEDIA_KEYERR_HARDWARECHANGE: 5, MEDIA_KEYERR_DOMAIN: 6};
  for (const [name, value] of Object.entries(ERRORS)) {
    defineProperty(WebKitMediaKeyError, name, {value, enumerable: true});
    defineProperty(WebKitMediaKeyError.prototype, name,
                   {value, enumerable: true});
  }

  const internals = new WeakMap();

  class WebKitMediaKeySession extends EventTarget {
    constructor() {
      throw new TypeError('Illegal constructor');
    }
    get keySystem() { return internals.get(this).keySystem; }
    get sessionId() { return internals.get(this).sessionId; }
    get error() { return internals.get(this).error; }

    update(key) {
      const self = internals.get(this);
      const bytes = bytesOf(key);
      if (!bytes || !bytes.byteLength) {
        throw domError('InvalidAccessError', 'The key is empty.');
      }
      const ckc = bytes.slice();
      self.ready
          .then((session) => session && session.update(ckc))
          .catch(() => self.fail(ERRORS.MEDIA_KEYERR_CLIENT));
    }

    close() {
      const self = internals.get(this);
      self.closed = true;
      self.ready.then((session) => session && session.close()).catch(() => {});
    }
  }
  for (const type of ['webkitkeymessage', 'webkitkeyadded', 'webkitkeyerror']) {
    eventHandlerProperty(WebKitMediaKeySession.prototype, type);
  }

  const MAX_KEY_REQUESTS = 64;
  const keyRequests = [];
  function takeKeyRequest(bytes) {
    let best = -1;
    keyRequests.forEach(({initData}, i) => {
      if (initData.every((byte, at) => byte === bytes[at]) &&
          (best < 0 || initData.length >= keyRequests[best].initData.length)) {
        best = i;
      }
    });
    return best < 0 ? 0 : keyRequests.splice(best, 1)[0].number;
  }

  function packSkdRequest(number, keySystem, type, bytes) {
    const encoder = new TextEncoder();
    const uint32 = (value) => {
      const out = new Uint8Array(4);
      new DataView(out.buffer).setUint32(0, value);
      return out;
    };
    const parts = [encoder.encode('cpsk'), uint32(number)];
    for (const text of [keySystem, type || 'video/mp4']) {
      const encoded = encoder.encode(text);
      parts.push(uint32(encoded.byteLength), encoded);
    }
    parts.push(bytes);
    const out = new Uint8Array(parts.reduce((n, p) => n + p.byteLength, 0));
    let offset = 0;
    for (const p of parts) {
      out.set(p, offset);
      offset += p.byteLength;
    }
    return out;
  }
  function createSession(keys, bytes, type) {
    const target = new EventTarget();
    Object.setPrototypeOf(target, WebKitMediaKeySession.prototype);
    const self = {keySystem: keys.keySystem, sessionId: '', error: null,
                  closed: false};
    self.fail = (code) => {
      if (self.closed) return;
      self.error = new WebKitMediaKeyError(code, 0);
      target.dispatchEvent(event('webkitkeyerror', {}));
    };
    internals.set(target, self);
    const keyRequest = takeKeyRequest(bytes);

    self.ready = (async () => {
      const mediaKeys = await internals.get(keys).mediaKeys;
      const session = mediaKeys.createSession('temporary');
      addListener.call(session, 'message', (e) => {
        if (self.closed) return;
        target.dispatchEvent(event('webkitkeymessage', {
          message: new Uint8Array(e.message),
          destinationURL: '',
        }));
      });
      addListener.call(session, 'keystatuseschange', () => {
        if (self.closed) return;
        for (const [, status] of session.keyStatuses) {
          if (status === 'usable') {
            target.dispatchEvent(event('webkitkeyadded', {}));
          } else if (status === 'internal-error') {
            self.fail(ERRORS.MEDIA_KEYERR_UNKNOWN);
          } else if (status === 'output-restricted' ||
                     status === 'output-downscaled') {
            self.fail(ERRORS.MEDIA_KEYERR_OUTPUT);
          }
        }
      });
      await session.generateRequest(
          'skd', packSkdRequest(keyRequest, keys.keySystem, type, bytes));
      return session;
    })();
    self.ready.catch(() => {
      self.fail(ERRORS.MEDIA_KEYERR_CLIENT);
    });
    return target;
  }

  class WebKitMediaKeys {
    constructor(keySystem) {
      if (!isKeySystem(keySystem)) {
        throw domError('NotSupportedError',
                       'Unsupported key system: ' + keySystem);
      }
      const mediaKeys = requestAccess.call(navigator, 'com.apple.fps', CONFIG)
                            .then((access) => access.createMediaKeys());
      mediaKeys.catch(() => {});
      internals.set(this, {keySystem, mediaKeys});
    }
    get keySystem() { return internals.get(this).keySystem; }

    createSession(type, initData) {
      if (typeof type === 'string' && !TYPES.has(type.toLowerCase())) {
        throw domError('NotSupportedError', 'Unsupported type: ' + type);
      }
      const bytes = bytesOf(initData);
      if (!bytes || !bytes.byteLength) {
        throw domError('InvalidAccessError', 'The initData is empty.');
      }
      return createSession(this, bytes.slice(), type);
    }

    static isTypeSupported(keySystem, type) {
      return isKeySystem(keySystem) &&
             (type === undefined || type === null ||
              TYPES.has(String(type).split(';')[0].trim().toLowerCase()));
    }
  }

  const elementKeys = new WeakMap();
  defineProperty(HTMLMediaElement.prototype, 'webkitKeys', {
    configurable: true,
    enumerable: true,
    get() { return elementKeys.get(this) || null; },
  });
  defineProperty(HTMLMediaElement.prototype, 'webkitSetMediaKeys', {
    configurable: true,
    writable: true,
    value: function webkitSetMediaKeys(keys) {
      if (keys !== null && !(keys instanceof WebKitMediaKeys)) {
        throw new TypeError('Not a WebKitMediaKeys.');
      }
      if (keys) {
        elementKeys.set(this, keys);
      } else {
        elementKeys.delete(this);
      }
    },
  });
  const forwarded = new WeakSet();
  function forwardNeedKey(e) {
    if (!e.isTrusted || forwarded.has(e) || e.initDataType !== 'skd' ||
        !(e.target instanceof HTMLMediaElement) || !e.initData) {
      return;
    }
    forwarded.add(e);
    const number = new DataView(e.initData).getUint32(0);
    const initData = new Uint8Array(e.initData.slice(4));
    defineProperty(e, 'initData', {value: initData.buffer});
    keyRequests.push({number, initData: initData.slice()});
    if (keyRequests.length > MAX_KEY_REQUESTS) keyRequests.shift();
    e.target.dispatchEvent(event('webkitneedkey', {initData}));
  }
  addListener.call(window, 'encrypted', forwardNeedKey, true);
  const forwarding = new WeakSet();
  function forwardNeedKeyFrom(element) {
    if (!forwarding.has(element)) {
      forwarding.add(element);
      addListener.call(element, 'encrypted', forwardNeedKey);
    }
  }
  eventHandlerProperty(HTMLMediaElement.prototype, 'webkitneedkey',
                       forwardNeedKeyFrom);
  defineProperty(HTMLMediaElement.prototype, 'addEventListener', {
    configurable: true,
    writable: true,
    value: function addEventListener(type, ...rest) {
      if (type === 'webkitneedkey') forwardNeedKeyFrom(this);
      return addListener.call(this, type, ...rest);
    },
  });

  for (const [name, value] of Object.entries({
         WebKitMediaKeys, WebKitMediaKeySession, WebKitMediaKeyError})) {
    defineProperty(window, name, {configurable: true, writable: true, value});
  }

  function installManagedMediaSource() {
    const NativeMediaSource = window.MediaSource;
    const addSourceBuffer = NativeMediaSource.prototype.addSourceBuffer;
    const bufferedOf = Object.getOwnPropertyDescriptor(
        SourceBuffer.prototype, 'buffered').get;
    const streaming = Symbol('streaming');

    const ranges = (list) => ({
      length: list.length,
      start(i) { return list[i][0]; },
      end(i) { return list[i][1]; },
    });
    const listOf = (timeRanges) => {
      const list = [];
      for (let i = 0; i < timeRanges.length; i++) {
        list.push([timeRanges.start(i), timeRanges.end(i)]);
      }
      return list;
    };
    const minus = (a, b) => {
      const out = [];
      for (let [start, end] of a) {
        for (const [bStart, bEnd] of b) {
          if (bEnd <= start || bStart >= end) continue;
          if (bStart > start) out.push([start, bStart]);
          start = Math.max(start, bEnd);
          if (start >= end) break;
        }
        if (start < end) out.push([start, end]);
      }
      return out;
    };

    class ManagedSourceBuffer extends SourceBuffer {
      constructor() {
        throw new TypeError('Illegal constructor');
      }
    }
    eventHandlerProperty(ManagedSourceBuffer.prototype, 'bufferedchange');

    class ManagedMediaSource extends NativeMediaSource {
      constructor() {
        super();
        this[streaming] = false;
        addListener.call(this, 'sourceopen', () => {
          if (!this[streaming]) {
            this[streaming] = true;
            this.dispatchEvent(new Event('startstreaming'));
          }
        });
      }
      get streaming() { return !!this[streaming]; }
      addSourceBuffer(type) {
        const buffer = addSourceBuffer.call(this, type);
        Object.setPrototypeOf(buffer, ManagedSourceBuffer.prototype);
        let before = [];
        const changed = () => {
          let after;
          try {
            after = listOf(bufferedOf.call(buffer));
          } catch (e) {
            return;
          }
          const added = minus(after, before);
          const removed = minus(before, after);
          before = after;
          if (added.length || removed.length) {
            buffer.dispatchEvent(event('bufferedchange', {
              addedRanges: ranges(added),
              removedRanges: ranges(removed),
            }));
          }
        };
        addListener.call(buffer, 'updateend', changed);
        return buffer;
      }
      static isTypeSupported(type) {
        return NativeMediaSource.isTypeSupported(type);
      }
    }
    for (const type of ['startstreaming', 'endstreaming']) {
      eventHandlerProperty(ManagedMediaSource.prototype, type);
    }

    const srcObject = Object.getOwnPropertyDescriptor(
        HTMLMediaElement.prototype, 'srcObject');
    const srcOf = Object.getOwnPropertyDescriptor(
        HTMLMediaElement.prototype, 'src');
    const attached = new WeakMap();
    defineProperty(HTMLMediaElement.prototype, 'srcObject', {
      configurable: true,
      enumerable: true,
      get() {
        const a = attached.get(this);
        if (a && srcOf.get.call(this) === a.url) return a.source;
        return srcObject.get.call(this);
      },
      set(value) {
        if (value instanceof NativeMediaSource) {
          const url = URL.createObjectURL(value);
          addListener.call(value, 'sourceopen',
                           () => URL.revokeObjectURL(url), {once: true});
          attached.set(this, {source: value, url});
          srcObject.set.call(this, null);
          srcOf.set.call(this, url);
          return;
        }
        attached.delete(this);
        srcObject.set.call(this, value);
      },
    });

    for (const [name, value] of Object.entries({
           ManagedMediaSource, ManagedSourceBuffer})) {
      defineProperty(window, name, {configurable: true, writable: true, value});
    }
  }
})();)JS"
