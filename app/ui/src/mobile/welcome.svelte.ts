// Whether the first opening is still to be answered: alone, or linked to a computer. Asked once.
const KEY = 'khairan.phone.welcomed';
function read(): boolean {
  try {
    return localStorage.getItem(KEY) === null;
  } catch {
    // Storage unavailable: never in the way.
    return false;
  }
}
let open = $state(read());
export const welcome = {
  get open() {
    return open;
  },
  over() {
    open = false;
    try {
      localStorage.setItem(KEY, '1');
    } catch {
      // As above.
    }
  },
};
