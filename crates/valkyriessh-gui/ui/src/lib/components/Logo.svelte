<script lang="ts">
  // ValkyrieSSH emblem rendered directly from the full-color app icon.
  export let size = 24;
  export let color = 'var(--accent)';
  export let title = 'ValkyrieSSH';
  void color;
</script>

<img
  src="/valkyrie-icon.png"
  alt={title}
  width={size}
  height={size}
  class="logo"
  draggable="false"
  style="--logo-size:{size}px;"
/>

<style>
  .logo {
    display: inline-block;
    width: var(--logo-size);
    height: var(--logo-size);
    border-radius: 6px;
    object-fit: contain;
    filter: drop-shadow(0 0 6px rgba(34, 211, 238, 0.35));
    flex-shrink: 0;
  }
</style>
