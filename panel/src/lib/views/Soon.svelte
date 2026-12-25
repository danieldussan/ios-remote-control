<script lang="ts">
  import { t, type Lang } from '$lib/i18n';
  import PageHead from './PageHead.svelte';

  let { lang, view }: { lang: Lang; view: 'automatizar' | 'asistente' } = $props();
</script>

<div class="view">
  <PageHead {lang} title={t(lang, `nav_${view}`)} />
  <section class="card">
    <h2>{t(lang, 'soon')}</h2>
    <p>{t(lang, `soon_${view}`)}</p>
  </section>
</div>
