R"JS(((wrap, report) => {
  'use strict';
  const {defineProperty, getOwnPropertyDescriptor} = Object;
  const {apply, construct} = Reflect;
  const {then} = Promise.prototype;
  const {addEventListener} = EventTarget.prototype;

  const watch = (holder, name, seen) => {
    const property = getOwnPropertyDescriptor(holder, name);
    if (!property) return;
    const part = property.value ? 'value' : 'set';
    property[part] = wrap(property[part], seen);
    defineProperty(holder, name, property);
  };
  const nameOf = (error) => error && error.name;
  const settle = (promise, event, done, ...words) => {
    apply(then, promise, [
      (value) => report(event, done(value), ...words),
      (error) => report(event, nameOf(error), ...words),
    ]);
  };
  const wordsOf = (type) => {
    if (typeof type !== 'string') return ['none'];
    const codecs = /codecs\s*=\s*"?([^"]*)/i.exec(type);
    return [type.split(';')[0].trim().toLowerCase(),
            ...(codecs ? codecs[1].split(',').map((c) => c.trim()) : [])];
  };
  const asked = (configs) => {
    const words = new Set();
    for (const config of configs) {
      const types = [...(config.initDataTypes || [])];
      for (const type of types.length ? types : ['none']) words.add(type);
    }
    for (const kind of ['audioCapabilities', 'videoCapabilities']) {
      for (const config of configs) {
        for (const {contentType} of config[kind] || []) {
          for (const word of wordsOf(contentType)) words.add(word);
        }
      }
    }
    return [...words];
  };

  report('layer',
         'WebKitMediaKeys' in window && 'ManagedMediaSource' in window &&
             !('chrome' in window) && /^Apple/.test(navigator.vendor) &&
             /Version\/\S+ Safari/.test(navigator.userAgent)
             ? 'ready' : 'missing');

  for (const [type, word] of [['click', 'click'], ['keydown', 'key']]) {
    apply(addEventListener, window, [type, (e) => {
      if (e.isTrusted) report(word);
    }, {capture: true, passive: true}]);
  }

  const {MediaSourceHandle, ManagedMediaSource} = window;
  const isA = (object, type) => !!type && object instanceof type;
  const kindOf = (object) =>
      object === null ? 'none'
      : isA(object, ManagedMediaSource) ? 'managed-media-source'
      : isA(object, MediaSource) ? 'media-source'
      : isA(object, MediaSourceHandle) ? 'media-source-handle'
      : isA(object, Blob) ? 'blob' : 'other';
  const {slice, text} = Blob.prototype;
  const made = new Map();
  watch(URL, 'createObjectURL', (self, [object], url, returned) => {
    if (!returned) return;
    const kind = kindOf(object);
    made.set(url, kind === 'blob' ? object : kind);
    if (isA(object, MediaSource)) {
      for (const type of ['sourceopen', 'sourceended', 'sourceclose']) {
        apply(addEventListener, object, [type, () => report(kind, type)]);
      }
    }
  });
  const describe = ({currentSrc, srcObject}) => {
    const object = made.get(currentSrc);
    if (isA(object, Blob)) {
      report('plays', 'blob', ...wordsOf(object.type || null));
      settle(apply(text, apply(slice, object, [0, 7]), []), 'blob-is-playlist',
             (start) => start === '#EXTM3U' ? 'yes' : 'no');
    } else if (object || srcObject) {
      report('plays', object || kindOf(srcObject));
    } else if (currentSrc.startsWith('blob:')) {
      report('plays', 'other');
    }
  };

  const states = new WeakMap();
  const hear = ({type, currentTarget: element, isTrusted, initDataType}) => {
    if (type === 'webkitneedkey') report(type);
    if (!isTrusted) return;
    if (type === 'encrypted') report(type, initDataType || 'none');
    if (type === 'loadstart') describe(element);
    if (type === 'error') {
      if (element.error) {
        report('element-error', String(element.error.code));
      } else {
        report('source-error');
      }
    }
    const state = ['ready-' + element.readyState,
                   'network-' + element.networkState];
    if (states.get(element) !== state.join()) {
      states.set(element, state.join());
      report('element', ...state);
    }
  };
  const listen = (element) => {
    if (states.has(element)) return;
    states.set(element, '');
    for (const type of ['loadstart', 'suspend', 'abort', 'error', 'emptied',
                        'stalled', 'loadedmetadata', 'loadeddata', 'canplay',
                        'playing', 'waiting', 'ended', 'encrypted',
                        'webkitneedkey']) {
      apply(addEventListener, element, [type, hear, true]);
    }
  };
  apply(addEventListener, window, ['loadstart', ({target}) => {
    if (isA(target, HTMLMediaElement)) listen(target);
  }, true]);
  watch(Document.prototype, 'createElement', (self, args, element) => {
    if (isA(element, HTMLMediaElement)) listen(element);
  });
  const media = HTMLMediaElement.prototype;
  watch(media, 'src', listen);
  watch(media, 'srcObject', (element, [object], error, returned) => {
    listen(element);
    report('source-object', returned ? 'set' : nameOf(error), kindOf(object));
  });
  watch(media, 'play', (element, args, promise) => {
    listen(element);
    report('play', 'called');
    settle(promise, 'play', () => 'started');
  });
  watch(media, 'canPlayType', (element, [type], answer) => {
    listen(element);
    report('can-play', answer || 'no', ...wordsOf(type));
  });
  watch(media, 'setMediaKeys', (element, [keys], promise) =>
      settle(promise, 'set-keys', () => keys ? 'set' : 'none'));
  watch(media, 'webkitSetMediaKeys', (element, [keys], error, returned) =>
      report('webkit-set-keys',
             !returned ? nameOf(error) : keys ? 'set' : 'none'));

  const isSupported = (event) => (holder, [type], answer) =>
      report(event, answer ? 'yes' : 'no', ...wordsOf(type));
  watch(MediaSource, 'isTypeSupported', isSupported('type-supported'));
  for (const source of [MediaSource, ManagedMediaSource]) {
    if (source) {
      watch(source.prototype, 'addSourceBuffer',
            (self, [type], buffer, returned) =>
                report('source-buffer', returned ? 'added' : nameOf(buffer),
                       ...wordsOf(type)));
    }
  }

  watch(Navigator.prototype, 'requestMediaKeySystemAccess',
        (self, [system, configs], promise) =>
            settle(promise, 'key-system', () => 'granted', system,
                   ...asked(configs)));
  watch(MediaCapabilities.prototype, 'decodingInfo',
        (self, [{audio, keySystemConfiguration: keys}], promise) => {
          if (keys) {
            settle(promise, 'decoding-info',
                   (info) => info.supported ? 'yes' : 'no', keys.keySystem,
                   keys.initDataType || 'none',
                   ...wordsOf(audio && audio.contentType));
          }
        });
  watch(MediaKeySystemAccess.prototype, 'createMediaKeys',
        (access, args, promise) =>
            settle(promise, 'create-keys', () => 'made', access.keySystem));
  watch(MediaKeys.prototype, 'setServerCertificate', (keys, args, promise) =>
      settle(promise, 'certificate', (taken) => taken ? 'yes' : 'no'));
  watch(MediaKeys.prototype, 'createSession', (keys, args, session, returned) =>
      report('session', returned ? 'made' : nameOf(session)));
  watch(MediaKeySession.prototype, 'generateRequest',
        (session, [type], promise) =>
            settle(promise, 'generate-request', () => 'made', type));

  const Keys = window.WebKitMediaKeys;
  if (Keys) {
    watch(Keys, 'isTypeSupported', (self, [system, type], answer) =>
        report('webkit-keys-type', answer ? 'yes' : 'no', system,
               ...wordsOf(type)));
    watch(Keys.prototype, 'createSession', (keys, [type], session, returned) =>
        report('webkit-session', returned ? 'made' : nameOf(session),
               ...wordsOf(type)));
    window.WebKitMediaKeys = new Proxy(Keys, {
      construct(target, args, as) {
        try {
          const keys = construct(target, args, as);
          report('webkit-keys', 'made', args[0]);
          return keys;
        } catch (error) {
          report('webkit-keys', nameOf(error), args[0]);
          throw error;
        }
      },
    });
  }
}))JS"
