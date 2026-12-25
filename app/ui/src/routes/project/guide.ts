// Guided preparation of the base context: a few questions whose answers are added to it.
import { tk } from '../../lib/i18n.svelte';

export const GUIDE = [
  { key: 'goal', label: tk('Objectif'), question: tk('À quoi sert le projet ? Ce qui doit être livré, pour qui.'), placeholder: tk('Ex. Refondre l’export comptable de Brindille pour la clôture de mars.') },
  { key: 'people', label: tk('Interlocuteurs'), question: tk('Qui participe aux réunions, avec quel rôle ?'), placeholder: tk('Ex. Léa (cheffe de projet côté client), Malik (comptable), moi (dev).') },
  { key: 'dates', label: tk('Échéances'), question: tk('Quelles sont les dates clés ?'), placeholder: tk('Ex. Recette le 3 mars, mise en production le 12 mars.') },
  { key: 'vocab', label: tk('Vocabulaire'), question: tk('Sigles, noms de code, outils propres au projet ?'), placeholder: tk('Ex. « FEC » = fichier des écritures comptables ; ticket NOVA-12.') },
  { key: 'watch', label: tk('Points d’attention'), question: tk('Chiffres, règles ou risques à surveiller ?'), placeholder: tk('Ex. TVA belge à 21 % ; pas de livraison le vendredi.') },
] as const;
