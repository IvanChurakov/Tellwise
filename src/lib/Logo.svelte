<script lang="ts">
  // The Tellwise mark: a speech bubble with an amber spark. Same drawing as the app icon
  // (src-tauri/icons/source/tellwise.svg).
  let { size = 16 }: { size?: number } = $props()
</script>

<svg width={size} height={size} viewBox="0 0 64 64" aria-hidden="true" class="logo">
  <rect x="2" y="2" width="60" height="60" rx="15" fill="#0b0e0c" stroke="#1f2622" stroke-width="1.5" />
  <path
    d="M17 18h30a5 5 0 0 1 5 5v14a5 5 0 0 1-5 5H31l-9 7v-7h-5a5 5 0 0 1-5-5V23a5 5 0 0 1 5-5z"
    fill="none"
    stroke="#4ade80"
    stroke-width="5"
    stroke-linejoin="round" />
  <path d="M32 23.5l2 5 5 2-5 2-2 5-2-5-5-2 5-2z" fill="#fbbf24" />
</svg>

<style>
  .logo {
    flex: none;
    display: block;
  }
</style>
