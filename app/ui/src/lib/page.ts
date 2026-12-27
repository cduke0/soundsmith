// What the page can take right now: a key, or a dropped file.

const TYPING = 'input:not([type=range]):not([type=checkbox]), textarea, select';

/** Whether a box is open. What is behind it has to stay as it is. */
export const boxOpen = () => !!document.querySelector('dialog[open]');
/** Whether a key is for the page: nobody is typing, and no box or menu is open. */
export const forPage = (e: KeyboardEvent) =>
  !(e.target as Element).matches?.(TYPING) && !document.querySelector('dialog[open], .menu:popover-open');
/** The same for a shortcut of one key, without Ctrl or Alt. */
export const singleKey = (e: KeyboardEvent) => !e.ctrlKey && !e.metaKey && !e.altKey && forPage(e);
