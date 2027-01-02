<script lang="ts">
  // Explicit trust confirmation for unknown SSH host keys before authentication (issue 3).
  import Modal from '#lib/components/Modal.svelte';
  import { Button, Icon } from '#lib/theme';
  import { hostKeyPrompt, settleHostKey } from '#lib/stores/hostKey';
  import { lastError } from '#lib/stores/notifications';
  import { answerHostKey, type HostKeyDecision } from '#lib/ipc/commands';

  async function decide(decision: HostKeyDecision): Promise<void> {
    const prompt = $hostKeyPrompt;
    if (!prompt) return;
    settleHostKey(prompt.requestId);
    await answerHostKey(prompt.requestId, decision).catch(() =>
      lastError.set('That connection stopped waiting for host-key confirmation.')
    );
  }
</script>

{#if $hostKeyPrompt}
  {@const prompt = $hostKeyPrompt}
  {@const target = prompt.port === 22 ? prompt.host : `${prompt.host}:${prompt.port}`}
  <Modal label="Unknown SSH host key" onClose={() => void decide('reject')} backdropCloses={false}>
    <div class="min-w-0 space-y-4 break-words px-5 py-4 max-sm:space-y-3 max-sm:px-2 max-sm:py-2 max-[320px]:px-1.5">
      <div class="space-y-1">
        <div class="flex min-w-0 items-center gap-2.5 max-sm:gap-2">
          <span class="shrink-0"><Icon name="shield" size={16} /></span>
          <h2 class="min-w-0 truncate text-sm font-semibold">Verify SSH host key</h2>
        </div>
        <p class="break-words text-xs text-muted">
          The authenticity of host <span class="break-all font-mono font-medium text-fg">{target}</span> cannot
          be established yet. Verify the fingerprint below before connecting.
        </p>
      </div>

      <div class="min-w-0 space-y-1.5 rounded-lg border border-default bg-surface-inset p-3 text-xs max-sm:p-2">
        <div class="flex min-w-0 items-start justify-between gap-2">
          <span class="shrink-0 text-muted">Host</span>
          <span class="min-w-0 break-all text-right font-mono text-fg">{target}</span>
        </div>
        <div class="flex min-w-0 items-start justify-between gap-2">
          <span class="shrink-0 text-muted">Algorithm</span>
          <span class="min-w-0 break-all text-right font-mono text-fg">{prompt.algorithm}</span>
        </div>
        <div class="space-y-1 pt-1">
          <div class="text-muted">SHA-256 Fingerprint</div>
          <div class="break-all rounded bg-surface px-2 py-1.5 font-mono text-[11px] text-fg select-all max-[320px]:px-1">
            {prompt.fingerprint}
          </div>
        </div>
      </div>

      <p class="break-words text-[11px] text-faint">
        Compare this fingerprint with one from a trusted source first — for example
        <code class="break-all font-mono">ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub</code>
        on the server, or ask its administrator. If you cannot verify it, Cancel.
      </p>

      <p class="break-words text-[11px] text-faint">
        Trust &amp; Save records this key in <code class="break-all font-mono">~/.ssh/known_hosts</code>.
        Trust Once allows it for this session only.
      </p>

      <div class="flex flex-wrap justify-end gap-2 max-[480px]:gap-1">
        <Button variant="ghost" type="button" onclick={() => void decide('reject')}>Cancel</Button>
        <Button variant="ghost" type="button" onclick={() => void decide('trust_once')}>
          Trust once
        </Button>
        <Button variant="primary" type="button" onclick={() => void decide('trust_save')}>
          Trust &amp; save
        </Button>
      </div>
    </div>
  </Modal>
{/if}
