export function format(t: (key: string) => string, i18n: { t(key: string): string }) {
  return t('util.generic') + i18n.t('util.receiver') + other.t('util.other')
}
