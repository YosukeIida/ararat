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

  const known = new WeakSet();
  const listen = (element) => {
    if (known.has(element)) return;
    known.add(element);
    apply(addEventListener, element, ['error', (e) => {
      if (e.isTrusted && element.error) {
        report('element-error', String(element.error.code));
      }
    }]);
  };
  const media = HTMLMediaElement.prototype;
  watch(media, 'src', listen);
  watch(media, 'play', (element, args, promise) => {
    listen(element);
    report('play', 'called');
    settle(promise, 'play', () => 'started');
  });
  watch(media, 'canPlayType', (element, [type], answer) =>
      report('can-play', answer || 'no', ...wordsOf(type)));

  const isSupported = (event) => (holder, [type], answer) =>
      report(event, answer ? 'yes' : 'no', ...wordsOf(type));
  watch(MediaSource, 'isTypeSupported', isSupported('type-supported'));
  for (const source of [MediaSource, window.ManagedMediaSource]) {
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
  watch(MediaKeySession.prototype, 'generateRequest',
        (session, [type], promise) =>
            settle(promise, 'generate-request', () => 'made', type));

  const Keys = window.WebKitMediaKeys;
  if (Keys) {
    watch(Keys, 'isTypeSupported', (self, [system, type], answer) =>
        report('webkit-keys-type', answer ? 'yes' : 'no', system,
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
