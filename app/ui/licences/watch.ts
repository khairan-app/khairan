// The app of the Wear OS watches is an app of its own: what it holds goes with it, in `watch/wear/src/main/assets/licences.txt`. Nobody
// reads that on a wrist: the page of the phone lists the same projects.
import { byHand } from './byHand.ts';

/** What Gradle says of it: `./gradlew :wear:dependencies --configuration releaseRuntimeClasspath`. */
const HELD = ['Android Jetpack', 'Google Play services', 'Guava ListenableFuture', 'JetBrains Java annotations', 'JSpecify', 'Kotlin', 'Kotlin coroutines', 'Protocol Buffers'];
export const inWatch = () => byHand().filter((p) => HELD.includes(p.name));

export function watchLicences(): string {
  const projects = inWatch();
  const names = projects.map((p) => `${p.name}: ${p.licence}, ${p.url}`).join('\n');
  const texts = new Set(projects.flatMap((p) => p.texts.map((text) => text.trim())));
  return `${['What this app holds, and the texts of the licences.', names, ...texts].join(`\n\n${'-'.repeat(80)}\n\n`)}\n`;
}
