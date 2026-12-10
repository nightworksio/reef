<template>
  <i18n path="legacy.path" tag="p"></i18n>
</template>

<script>
export default {
  methods: {
    label() {
      return this.$t('legacy.method') + this.$i18n.t('legacy.global')
    },
  },
}
</script>

<i18n lang="yaml">
en:
  hello: Hello
</i18n>
