// The app of the Wear OS watches is an app of its own: what it holds goes with it, in `watch/wear/src/main/assets/licences.txt`. Nobody
// reads that on a wrist: the page of the phone lists the same projects.
import { byHand } from './byHand.ts';
import { asText, gathered } from './collect.ts';

/** What Gradle says of it: `./gradlew :wear:dependencies --configuration releaseRuntimeClasspath`. */
const HELD = ['Android Jetpack', 'Google Play services', 'Guava ListenableFuture', 'JetBrains Java annotations', 'JSpecify', 'Kotlin', 'Kotlin coroutines', 'Protocol Buffers'];
export const inWatch = () => byHand().filter((p) => HELD.includes(p.name));

export const watchLicences = () => asText(gathered(inWatch()), 'The app of the watch holds what follows, each part under its own license. The texts come after the list.');
