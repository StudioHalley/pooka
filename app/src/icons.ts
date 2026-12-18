// Icônes du cœur, en traits sur 16 × 16, de la couleur du texte (le CSS de la page leur donne
// trait et taille). Un plugin en nomme une sur un bouton de carte (`icon` d'une action, voir
// live.ts) : elle remplace le libellé, qui devient l'infobulle.
const svg = (paths: string) => `<svg viewBox="0 0 16 16" aria-hidden="true">${paths}</svg>`;

export const ICONS: Record<string, string> = {
  /** Modifier, annoter : un crayon. */
  edit: svg('<path d="M11 2.5l2.5 2.5L6 12.5l-3.3.8.8-3.3z"/><path d="M9.5 4l2.5 2.5"/>'),
  /** Ouvrir (dans l'application par défaut) : une flèche qui sort d'un cadre. */
  open: svg('<path d="M9.5 2.5h4v4"/><path d="M13.5 2.5l-6 6"/><path d="M12 9.5v3a1 1 0 0 1-1 1H3.5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h3"/>'),
  /** Montrer dans son dossier. */
  folder: svg('<path d="M1.5 4.5a1 1 0 0 1 1-1h3.3l1.5 1.5h6.2a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1z"/>'),
  /** Copier dans le presse-papiers. */
  copy: svg('<rect x="5" y="5" width="9" height="9" rx="1.5"/><path d="M11 5V3.5A1.5 1.5 0 0 0 9.5 2h-6A1.5 1.5 0 0 0 2 3.5v6A1.5 1.5 0 0 0 3.5 11H5"/>'),
  /** Le clavier, pour la page d'une carte web. */
  keyboard: svg('<rect x="1.5" y="4" width="13" height="8.5" rx="1.5"/><path d="M4 7h1M7.5 7h1M11 7h1M5 9.8h6"/>'),
  /** Fait. */
  done: svg('<path d="M3 8.5l3.2 3L13 4.5"/>'),
  /** Options, réglages : un engrenage. */
  gear: svg(
    '<path d="M6.8 3.5L7.1 1.5h1.8l.3 2 1.2.4 1.6-1.2 1.3 1.3-1.2 1.7.4 1.1 2 .3v1.8l-2 .3-.4 1.1 1.2 1.7-1.3 1.3-1.6-1.2-1.2.4-.3 2H7.1l-.3-2-1.1-.4L4 13.3 2.7 12l1.2-1.7-.4-1.1-2-.3V7.1l2-.3.4-1.2L2.7 4 4 2.7l1.6 1.2z"/><circle cx="8" cy="8" r="2.2"/>',
  ),
};
