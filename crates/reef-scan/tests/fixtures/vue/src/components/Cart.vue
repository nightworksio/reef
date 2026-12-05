<template>
  <section>
    <h1>{{ $t('cart.title') }}</h1>
    <p v-t="'cart.intro'"></p>
    <p v-t="{ path: 'cart.object', args: { n: 1 } }"></p>
    <i18n-t keypath="cart.terms" tag="p">
      <a>{{ t('cart.link') }}</a>
    </i18n-t>
    <button :title="t(`cart.actions.${action}`)">{{ $tc('cart.items', count) }}</button>
    <template v-if="local">
      <span>{{ t('local.hello') }}</span>
    </template>
  </section>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t, te } = useI18n()
const label = te('cart.label') ? t('cart.label', { name: user.name }) : ''
</script>

<i18n>
{
  "en": { "local": { "hello": "Hello" } },
  "nl": { "local": { "hello": "Hallo" } }
}
</i18n>
