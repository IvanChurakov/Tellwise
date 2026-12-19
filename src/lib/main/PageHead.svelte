<script lang="ts">
  // The title and one line under it, the same on every settings page.
  let { title, lede }: { title: string; lede?: string } = $props()
</script>

<header>
  <h1>{title}</h1>
  {#if lede}<p>{lede}</p>{/if}
</header>

<style>
  header {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 600;
    line-height: 1.2;
    letter-spacing: -0.01em;
  }
  p {
    margin: 0;
    color: var(--muted);
  }
</style>
