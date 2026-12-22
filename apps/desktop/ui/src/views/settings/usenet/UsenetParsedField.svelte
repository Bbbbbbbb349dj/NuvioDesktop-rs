<script lang="ts" generics="T">
  import { untrack } from "svelte";
  import SettingsOutlinedTextField from "../../../lib/settings/SettingsOutlinedTextField.svelte";

  // `ParsedField` (`UsenetSortingPage.kt`): a text field for a value that is not text. It keeps
  // what is typed, such as "1." or "en, ", and passes the value on whenever the text parses; an
  // outside change, such as an import, replaces it.
  let {
    value,
    label,
    format,
    parse,
    onValue,
  }: {
    value: T;
    label: string;
    format: (value: T) => string;
    parse: (text: string) => T | null;
    onValue: (value: T) => void;
  } = $props();

  const same = (a: T | null, b: T) => JSON.stringify(a) === JSON.stringify(b);

  let text = $state(untrack(() => format(value)));

  // `LaunchedEffect(value)`.
  $effect(() => {
    const current = value;
    untrack(() => {
      if (!same(parse(text), current)) text = format(current);
    });
  });

  function typed(next: string) {
    text = next;
    const parsed = parse(next);
    if (parsed !== null && !same(parsed, value)) onValue(parsed);
  }
</script>

<SettingsOutlinedTextField bind:value={() => text, typed} {label} />
