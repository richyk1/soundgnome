<script lang="ts">
  let { what, onRetry }: { what: string; onRetry: () => void } = $props();
</script>

<!-- The server's own wording never reaches the page; the person can only retry. -->
<div class="callout callout-error" role="alert">
  <i class="pxi pxi-square-alert" aria-hidden="true"></i>
  <div class="callout-body"><strong>Couldn't load {what}</strong></div>
  <button class="btn-secondary btn-sm retry" onclick={onRetry}>Try again</button>
</div>

<style>
  .retry { margin-left: auto; flex: 0 0 auto; }
</style>
