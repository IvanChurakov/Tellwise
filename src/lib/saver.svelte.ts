// Saving the same way everywhere: shortly after the last change, when the form closes, or at once
// with the button. The button says whether everything is saved.

/** Long enough to see "Save" turn into "Saved", short enough not to lose much. */
const DELAY = 1500

export class Saver {
  #dirty = $state(false)
  #busy = $state(false)
  #timer: ReturnType<typeof setTimeout> | undefined

  constructor(
    private write: () => Promise<unknown>,
    private onError: (msg: string) => void,
  ) {}

  get saved() {
    return !this.#dirty && !this.#busy
  }

  changed = () => {
    this.#dirty = true
    clearTimeout(this.#timer)
    this.#timer = setTimeout(this.flush, DELAY)
  }

  flush = async () => {
    clearTimeout(this.#timer)
    if (!this.#dirty) return
    this.#dirty = false
    this.#busy = true
    try {
      await this.write()
    } catch (e) {
      // Still unsaved: the button stays on.
      this.#dirty = true
      this.onError(String(e))
    }
    this.#busy = false
  }

  /** What is being edited is gone. */
  drop = () => {
    clearTimeout(this.#timer)
    this.#dirty = false
  }
}
