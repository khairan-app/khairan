import type { Lang } from '../lib/i18n.svelte';

/** The privacy policy, for the page « Confidentialité »: `docs/privacy-policy.md`, the one the App Store and Google Play link to. */
export const privacyPolicy = (lang: Lang) => `https://github.com/khairan-app/khairan/blob/main/docs/privacy-policy${lang === 'fr' ? '.fr' : ''}.md`;
