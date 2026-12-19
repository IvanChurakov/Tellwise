<script lang="ts">
  // The thank-you letter: written by Claude, edited and sent by the user from their own mail.
  import { onDestroy, untrack } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import { Saver } from '../saver.svelte'
  import SaveButton from '../SaveButton.svelte'
  import { saveLetter, writeLetter, type SavedSession, type SttLanguage } from '../ipc'
  import Icon from '../Icon.svelte'

  let {
    session,
    hasKey,
    onError,
    onKeys,
    onSaved,
  }: {
    session: SavedSession
    hasKey: boolean
    onError: (msg: string) => void
    onKeys: () => void
    onSaved: (letter: string) => void
  } = $props()

  let text = $state(untrack(() => session.letter))
  let language = $state<SttLanguage>('auto')
  let writing = $state(false)
  let copied = $state(false)

  const saver = new Saver(
    () => {
      onSaved(text)
      return saveLetter(session.id, text)
    },
    (e) => onError(e),
  )

  async function write() {
    await saver.flush()
    writing = true
    try {
      text = await writeLetter(session.id, language)
      onSaved(text)
    } catch (e) {
      onError(String(e))
    }
    writing = false
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(text)
      copied = true
      setTimeout(() => (copied = false), 1500)
    } catch (e) {
      onError(String(e))
    }
  }

  onDestroy(saver.flush)
</script>

<div class="bar">
  <label>
    {t('letter.language')}
    <select bind:value={language}>
      <option value="auto">{t('letter.lang_auto')}</option>
      <option value="uk">{t('interview.lang_uk')}</option>
      <option value="en">{t('interview.lang_en')}</option>
      <option value="no">{t('interview.lang_no')}</option>
      <option value="it">{t('interview.lang_it')}</option>
    </select>
  </label>
  <span class="spacer"></span>
  {#if hasKey}
    <button class:main={!text.trim()} disabled={writing} onclick={write}>
      <Icon name="spark" size={13} />{writing ? t('letter.writing') : text.trim() ? t('prep.redraft') : t('letter.write')}
    </button>
  {:else}
    <button title={t('prep.no_key')} onclick={onKeys}>{t('preflight.fix_key')}</button>
  {/if}
  <button disabled={!text.trim()} onclick={copy}><Icon name={copied ? 'check' : 'copy'} size={13} />{copied ? t('answer.copied') : t('answer.copy')}</button>
</div>
<textarea
  rows="14"
  aria-label={t('hist.tab_letter')}
  placeholder={t('letter.placeholder')}
  disabled={writing}
  bind:value={text}
  oninput={saver.changed}
  onfocusout={saver.flush}></textarea>
<div class="under">
  <p>{t('letter.hint')}</p>
  <SaveButton saved={saver.saved} onSave={saver.flush} />
</div>

<style>
  .under {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  label {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: 12px;
  }
  .spacer {
    flex: 1;
  }
  select,
  textarea {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--text);
    font-size: 13px;
  }
  select {
    height: 31px;
    padding: 0 8px;
  }
  option {
    background: var(--panel-solid);
    color: var(--text);
  }
  textarea {
    flex: none;
    padding: 9px 11px;
    line-height: 1.55;
    resize: vertical;
  }
  select:focus,
  textarea:focus {
    border-color: var(--accent);
    outline: none;
  }
  textarea:disabled {
    opacity: 0.6;
  }
  ::placeholder {
    color: var(--faint);
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 11px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font-size: 12.5px;
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    border-color: var(--accent);
  }
  button.main {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  p {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
</style>
