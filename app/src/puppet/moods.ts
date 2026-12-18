// État de l'avatar paramétrique (puppet.ts) : les paramètres, leurs bornes, et une humeur par
// expression. Une humeur n'est qu'un jeu de valeurs cibles ; l'avatar y glisse par des ressorts.

/** Paramètres de l'avatar, ceux que dessine puppet.ts. Les noms restent en anglais : un plugin
 *  pourra les envoyer tels quels. */
export type Params = {
  /** Ouverture des yeux (0 : fermés). */
  open: number;
  /** Plissement : la paupière du bas remonte en arc (yeux rieurs). */
  squint: number;
  /** Sourire (négatif : moue). */
  smile: number;
  /** Coin de bouche relevé à droite, avec la fossette (le farceur). */
  smirk: number;
  /** Bouche ouverte. */
  mouth: number;
  /** Hauteur des sourcils, en unités du dessin. */
  browUp: number;
  /** Angle des sourcils (positif : intérieurs relevés, triste ; négatif : froncés). */
  browTilt: number;
  /** Le sourcil droit monte (ou descend) seul, en unités du dessin. */
  browAsym: number;
  /** Taille des pupilles. */
  pupil: number;
  /** Oreilles, en degrés (négatif : couchées). */
  ear: number;
  /** Tête penchée, en degrés. */
  tilt: number;
  /** Amplitude des battements de queue, en degrés. */
  tailAmp: number;
  /** Vitesse des battements de queue, en radians par seconde. */
  tailSpeed: number;
  /** Clin d'œil : l'œil droit se ferme. */
  wink: number;
  /** Joues roses. */
  blush: number;
  /** Larme. */
  tear: number;
  /** Yeux en cœur. */
  heart: number;
  /** Yeux en croix. */
  cross: number;
  /** Petits « z » du sommeil. */
  zzz: number;
};

export type Param = keyof Params;

/** Bornes de chaque paramètre. */
export const RANGES: Record<Param, [number, number]> = {
  open: [0, 1],
  squint: [0, 1],
  smile: [-1, 1],
  smirk: [-1, 1],
  mouth: [0, 1],
  browUp: [-30, 60],
  browTilt: [-1, 1],
  browAsym: [-40, 40],
  pupil: [0.5, 1.4],
  ear: [-20, 15],
  tilt: [-12, 12],
  tailAmp: [0, 20],
  tailSpeed: [0.3, 8],
  wink: [0, 1],
  blush: [0, 1],
  tear: [0, 1],
  heart: [0, 1],
  cross: [0, 1],
  zzz: [0, 1],
};

export const PARAMS = Object.keys(RANGES) as Param[];

/** Une humeur : des valeurs qui remplacent celles du repos, et au besoin un regard imposé (de -1 à
 *  1 sur chaque axe, négatif : à gauche, en haut). */
type Mood = Partial<Params> & { gaze?: [number, number] };

/** Le repos : un petit sourire. Chaque personnage peut y ajouter le sien (`rest` de son
 *  `data-rig` : le sourire en coin du farceur pour Pooka). */
const NEUTRAL: Params = {
  open: 1,
  squint: 0,
  smile: 0.3,
  smirk: 0,
  mouth: 0,
  browUp: 0,
  browTilt: 0,
  browAsym: 0,
  pupil: 1,
  ear: 0,
  tilt: 0,
  tailAmp: 6,
  tailSpeed: 1.6,
  wink: 0,
  blush: 0,
  tear: 0,
  heart: 0,
  cross: 0,
  zzz: 0,
};

/** Les 15 expressions des personnages (`with_emotions!` de relay.rs), en humeurs. */
const MOODS: Record<string, Mood> = {
  neutral: {},
  happy: { open: 0.95, squint: 0.4, smile: 1, smirk: 0, mouth: 0.3, browUp: 14, browTilt: 0.1, pupil: 1.1, ear: 6, tilt: 3, tailAmp: 13, tailSpeed: 4 },
  joy: { open: 0.9, squint: 0.85, smile: 1, smirk: 0, mouth: 0.7, browUp: 22, browTilt: 0.1, pupil: 1.1, ear: 10, tailAmp: 15, tailSpeed: 5, blush: 1 },
  sad: { open: 0.7, smile: -0.75, smirk: 0, browUp: 6, browTilt: 0.95, pupil: 1.22, ear: -15, tilt: 6, tailAmp: 2, tailSpeed: 0.7, tear: 1 },
  angry: { open: 0.78, squint: 0.15, smile: -0.45, smirk: 0, mouth: 0.05, browUp: -12, browTilt: -1, pupil: 0.8, ear: -4, tailAmp: 5, tailSpeed: 5 },
  surprised: { smile: 0, smirk: 0, mouth: 0.75, browUp: 48, browTilt: 0.2, pupil: 0.62, ear: 10, tailAmp: 3, tailSpeed: 6 },
  sleepy: { open: 0, smile: 0.15, smirk: 0, mouth: 0.06, browUp: -4, browTilt: 0.2, ear: -9, tilt: 9, tailAmp: 1.5, tailSpeed: 0.5, zzz: 1, gaze: [0, 0.3] },
  blink: { open: 0 },
  wink: { smile: 0.8, smirk: 0.3, mouth: 0.1, wink: 1, browUp: 8, browAsym: -12, ear: 4, tilt: -3, tailAmp: 9, tailSpeed: 3 },
  love: { open: 0.9, squint: 0.3, smile: 1, smirk: 0, mouth: 0.15, browUp: 16, browTilt: 0.2, ear: 8, tilt: 4, tailAmp: 12, tailSpeed: 3.5, heart: 1, blush: 0.8 },
  dizzy: { smile: -0.2, smirk: 0.3, mouth: 0.3, browUp: 10, browTilt: 0.5, browAsym: 15, ear: -6, tilt: -6, tailAmp: 4, tailSpeed: 2, cross: 1 },
  look_left: { gaze: [-1, 0] },
  look_right: { gaze: [1, 0] },
  suspicious: { open: 0.55, squint: 0.35, smile: -0.1, smirk: 0.6, browUp: -6, browTilt: -0.4, browAsym: 28, pupil: 0.9, ear: -3, tilt: -3, gaze: [0.8, 0] },
  thinking: { open: 0.9, smile: 0, smirk: 0.5, browUp: 6, browTilt: 0.2, browAsym: 24, ear: 2, tilt: -5, tailAmp: 4, tailSpeed: 1, gaze: [0.5, -0.8] },
};

/** Valeurs brutes reçues d'un plugin ou de la ligne de commande (`brow_up`, nom du protocole :
 *  `PARAMS` de relay.rs), en paramètres (`browUp`), ramenées dans leurs bornes. Un nom inconnu est
 *  ignoré (Rust les a déjà refusés). */
export function fromProtocol(values: Record<string, number>): Partial<Params> {
  const out: Partial<Params> = {};
  for (const [name, value] of Object.entries(values)) {
    const param = name.replace(/_(\w)/g, (_, c: string) => c.toUpperCase()) as Param;
    if (!Object.hasOwn(RANGES, param) || !Number.isFinite(value)) continue;
    const [min, max] = RANGES[param];
    out[param] = Math.min(max, Math.max(min, value));
  }
  return out;
}

export function hasMood(name: string): boolean {
  return Object.hasOwn(MOODS, name);
}

/** Valeurs complètes d'une humeur (le repos pour une humeur inconnue), sur le repos `rest` du
 *  personnage, et son regard imposé. */
export function preset(name: string, rest: Partial<Params> = {}): { params: Params; gaze: [number, number] | null } {
  const { gaze, ...values } = MOODS[name] ?? {};
  return { params: { ...NEUTRAL, ...rest, ...values }, gaze: gaze ?? null };
}
