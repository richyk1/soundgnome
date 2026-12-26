<script lang="ts">
  import type { LinkMode } from './LinkModes.svelte';
  import LinkProblems from './LinkProblems.svelte';
  import OnlineCheck from './OnlineCheck.svelte';

  let { active, onOpenInLibrary }: {
    active: boolean;
    onOpenInLibrary?: (tab: 'artists' | 'albums', id: number) => void;
  } = $props();

  let mode: LinkMode = $state('problems');
</script>

<!-- Each view draws the switch in its own toolbar, next to its own actions. -->
<div hidden={mode !== 'problems'}>
  <LinkProblems active={active && mode === 'problems'} {mode} onmode={(next) => { mode = next; }} {onOpenInLibrary} />
</div>
<div hidden={mode !== 'online'}>
  <OnlineCheck active={active && mode === 'online'} {mode} onmode={(next) => { mode = next; }} />
</div>
