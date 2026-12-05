import { Trans, useTranslation } from 'react-i18next';
import i18next from 'i18next';

export function Profile({ status }: { status: string }) {
  const { t } = useTranslation(['profile', 'common'], { keyPrefix: 'page' });
  return (
    <div title={t('title')}>
      <Trans i18nKey="welcome" ns="profile" />
      {t('common:save')}
      {t(`status.${status}`)}
      {t('friend', { context: 'male', count: 2 })}
      {t('other', { ns: 'extra' })}
      {t(['first', 'second'])}
    </div>
  );
}

export function Plain() {
  return i18next.t('plain.key');
}

export function label() {
  const t = i18next.getFixedT(null, 'fixed', 'pre');
  return t('label');
}
