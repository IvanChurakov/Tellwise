<script lang="ts">
  // The context profile: four text fields and files, saved a moment after each change.
  import { onMount } from 'svelte'
  import { t, type MsgKey } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import {
    getProfile,
    setProfile,
    PROFILE_MAX_PDF_MB,
    PROFILE_MAX_PDFS,
    PROFILE_MAX_TEXT,
    type Profile,
    type ProfileFile,
  } from '../ipc'

  let { onError }: { onError: (msg: string) => void } = $props()

  let profile = $state<Profile | null>(null)
  let saved = $state(false)
  let timer: ReturnType<typeof setTimeout> | undefined
  let picker: HTMLInputElement | undefined = $state()

  const fields: { key: 'about' | 'job' | 'company' | 'notes'; label: MsgKey; ph: MsgKey; rows: number }[] = [
    { key: 'about', label: 'profile.section_about', ph: 'profile.about_ph', rows: 6 },
    { key: 'job', label: 'profile.section_job', ph: 'profile.job_ph', rows: 4 },
    { key: 'company', label: 'profile.section_company', ph: 'profile.company_ph', rows: 3 },
    { key: 'notes', label: 'profile.section_notes', ph: 'profile.notes_ph', rows: 3 },
  ]

  const textChars = $derived(
    profile
      ? [profile.about, profile.job, profile.company, profile.notes].join('').length +
          profile.files.filter((f) => f.kind === 'text').reduce((n, f) => n + f.content.length, 0)
      : 0,
  )

  function save(now = false) {
    clearTimeout(timer)
    saved = false
    const run = () => {
      if (!profile) return
      setProfile($state.snapshot(profile))
        .then(() => (saved = true))
        .catch((e) => onError(String(e)))
    }
    if (now) run()
    else timer = setTimeout(run, 700)
  }

  function toBase64(buf: ArrayBuffer): string {
    const bytes = new Uint8Array(buf)
    let bin = ''
    for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
    return btoa(bin)
  }

  async function addFiles(list: FileList | null) {
    if (!profile || !list) return
    const added: ProfileFile[] = []
    for (const file of Array.from(list)) {
      const ext = file.name.toLowerCase().split('.').pop()
      if (ext === 'pdf') {
        if (file.size > PROFILE_MAX_PDF_MB * 1024 * 1024) {
          onError(t('profile.err_pdf_too_big', { name: file.name, mb: PROFILE_MAX_PDF_MB }))
          continue
        }
        added.push({ name: file.name, kind: 'pdf', content: toBase64(await file.arrayBuffer()) })
      } else if (ext === 'txt' || ext === 'md') {
        added.push({ name: file.name, kind: 'text', content: await file.text() })
      } else {
        onError(t('profile.err_type', { name: file.name }))
      }
    }
    if (!added.length) return
    const before = profile.files
    profile.files = [...before.filter((f) => !added.some((a) => a.name === f.name)), ...added]
    try {
      await setProfile($state.snapshot(profile))
      saved = true
    } catch (e) {
      profile.files = before
      onError(String(e))
    }
  }

  function removeFile(name: string) {
    if (!profile) return
    profile.files = profile.files.filter((f) => f.name !== name)
    save(true)
  }

  onMount(() => {
    getProfile()
      .then((p) => (profile = p))
      .catch((e) => onError(String(e)))
    return () => {
      // Leaving the tab must not lose the last keystrokes.
      if (timer) save(true)
    }
  })
</script>

{#if profile}
  <section class="profile">
    <h3>{t('profile.title')}</h3>
    <p class="hint">{t('profile.hint')}</p>

    {#each fields as f (f.key)}
      <label class="field">
        <span>{t(f.label)}</span>
        <textarea
          rows={f.rows}
          placeholder={t(f.ph)}
          bind:value={profile[f.key]}
          oninput={() => save()}
          onblur={() => timer && save(true)}></textarea>
      </label>
    {/each}
    <div class="meta">
      <span class:over={textChars > PROFILE_MAX_TEXT}>{t('profile.chars', { n: textChars.toLocaleString(), max: PROFILE_MAX_TEXT.toLocaleString() })}</span>
      <span class="spacer"></span>
      {#if saved}<span class="ok">{t('common.saved')}</span>{/if}
    </div>

    <h3>{t('profile.files')}</h3>
    {#if profile.files.length}
      <ul class="files">
        {#each profile.files as file (file.name)}
          <li>
            <span class="kind">{file.kind === 'pdf' ? 'PDF' : 'TXT'}</span>
            <span class="name" title={file.name}>{file.name}</span>
            <button class="icon" title={t('profile.remove_file', { name: file.name })} aria-label={t('profile.remove_file', { name: file.name })} onclick={() => removeFile(file.name)}>
              <Icon name="close" size={12} />
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="add">
      <button onclick={() => picker?.click()}>{t('profile.add_files')}</button>
      <span class="hint">{t('profile.files_hint', { mb: PROFILE_MAX_PDF_MB, max: PROFILE_MAX_PDFS })}</span>
      <input
        bind:this={picker}
        type="file"
        accept=".txt,.md,.pdf"
        multiple
        hidden
        onchange={(e) => {
          addFiles(e.currentTarget.files)
          e.currentTarget.value = ''
        }} />
    </div>
  </section>
{/if}

<style>
  .profile {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  h3 {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
  }
  textarea {
    resize: vertical;
    min-height: 48px;
    padding: 6px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--text);
    font: inherit;
    font-size: 12.5px;
    line-height: 1.5;
  }
  textarea:focus {
    border-color: var(--accent);
    outline: none;
  }
  .meta {
    display: flex;
    color: var(--muted);
    font-family: var(--font-mono);
    font-size: 11px;
  }
  .meta .over {
    color: var(--danger-text);
  }
  .spacer {
    flex: 1;
  }
  .ok {
    color: var(--accent);
  }
  .files {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .files li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 4px 4px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    font-size: 12px;
  }
  .kind {
    color: var(--muted);
    font-family: var(--font-mono);
    font-size: 10px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .add button {
    flex: none;
    padding: 5px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font-size: 12px;
    cursor: pointer;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .icon:hover {
    background: var(--hover);
    color: var(--text);
  }
  .add {
    display: flex;
    align-items: center;
    gap: 10px;
  }
</style>
