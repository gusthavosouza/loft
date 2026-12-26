// Loaded before every test file (`--import` in package.json's test script): the tests run in en-US and UTC whatever the
// machine's language and time zone. Node takes both from the system, and on Windows no variable sets the language, so
// the calls that name no locale get en-US here. A locale a test names is kept.
const LOCALE = "en-US";
process.env.TZ = "UTC";

/** Puts en-US in the locale argument (at `at`) of a method called without one. */
function fixLocale(proto: object, name: string, at = 0) {
  const native = (proto as any)[name] as (...args: unknown[]) => unknown;
  Object.defineProperty(proto, name, {
    configurable: true,
    writable: true,
    value(this: unknown, ...args: unknown[]) {
      if (args[at] === undefined) args[at] = LOCALE;
      return native.apply(this, args);
    },
  });
}

for (const name of ["toLocaleString", "toLocaleDateString", "toLocaleTimeString"]) fixLocale(Date.prototype, name);
for (const proto of [Number.prototype, BigInt.prototype]) fixLocale(proto, "toLocaleString");
for (const name of ["toLocaleLowerCase", "toLocaleUpperCase"]) fixLocale(String.prototype, name);
fixLocale(String.prototype, "localeCompare", 1);

const named = ([locale = LOCALE, ...rest]: unknown[]) => [locale, ...rest];
for (const name of ["Collator", "DateTimeFormat", "ListFormat", "NumberFormat", "PluralRules", "RelativeTimeFormat", "Segmenter"]) {
  const proxy: object = new Proxy((Intl as any)[name], {
    apply: (target, self, args) => Reflect.apply(target, self, named(args)),
    construct: (target, args, newTarget) => Reflect.construct(target, named(args), newTarget === proxy ? target : newTarget),
  });
  (Intl as any)[name] = proxy;
}
