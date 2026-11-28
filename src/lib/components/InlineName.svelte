<script lang="ts">
  // A name being edited in place. Enter or leaving it keeps the new name;
  // Escape keeps the old one.
  let {
    value,
    label,
    done,
  }: { value: string; label: string; done: (name: string | null) => void } = $props();

  let finished = false;

  function finish(name: string | null) {
    // Removing the input makes it lose the focus, which must not count again.
    if (finished) return;
    finished = true;
    done(name);
  }

  function selected(input: HTMLInputElement) {
    input.focus();
    input.select();
  }
</script>

<input
  {@attach selected}
  aria-label={label}
  {value}
  spellcheck="false"
  maxlength="80"
  onblur={(event) => finish(event.currentTarget.value)}
  onkeydown={(event) => {
    if (event.key === 'Enter') finish(event.currentTarget.value);
    else if (event.key === 'Escape') finish(null);
    else return;
    event.preventDefault();
  }}
/>

<style>
  input {
    flex: 1;
    min-width: 0;
    padding: 1px 4px;
    border: 1px solid #5aa9ff;
    border-radius: 3px;
    background: #0f1216;
    color: inherit;
    font: inherit;
  }
</style>
