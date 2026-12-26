// Whether the example meeting is still offered on the first day; erased, it does not come back.
const KEY = 'khairan.phone.example.erased';
function read(): boolean {
  try {
    return localStorage.getItem(KEY) !== null;
  } catch {
    return false;
  }
}
let erased = $state(read());
export const example = {
  get offered() {
    return !erased;
  },
  hide() {
    erased = true;
    try {
      localStorage.setItem(KEY, '1');
    } catch {
      // Storage unavailable: offered again at the next start.
    }
  },
};
