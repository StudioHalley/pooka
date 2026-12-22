<!-- This is a Kanban Board file created with MD Kanban extension -->

# Pooka

## Planned

### Agents (MCP)

#### Tester update_card depuis Claude Code (client MCP)
<!-- id: task-1797951211208-10 -->
La carte vivante est livrée (voir Shipped) et testée depuis Hermes ; reste à la voir depuis Claude Code, qui passe par le même serveur `pooka-mcp`.
- [ ] Appeler `show_card` avec un `id`, puis `update_card`, depuis Claude Code
Tags: `mcp` `agent` `test`

#### Introspection de l'avatar (get_state, capacités, écrans)
<!-- id: task-1797951211208-3 -->
Le schéma dit « ignoré si le personnage ne l'a pas », mais l'agent ne sait pas quelles émotions le personnage actif supporte, ni où il est. `move` ne connaît qu'un seul écran.
- [ ] Outil `get_state` / `capabilities` : personnage actif, émotions supportées, profils, écrans
- [ ] `set_character` et `show` / `hide` depuis MCP
- [ ] `move` accepte un écran (index) ou une position relative au curseur
Tags: `mcp` `agent`

#### Priorités et sources entre agents (et mode réunion)
<!-- id: task-1797951211208-4 -->
Le même avatar est piloté par Hermes (MCP), Claude Code (plugin), le chat Ollama et le bus Valkey. Deux agents peuvent se couper la parole.
- [ ] Source et priorité par message (permission > question > annonce), file d'attente
- [ ] Mode réunion : `meeting.start` / `meeting.end` du plugin Contexte coupent TTS et bulles, puis restaurent
Tags: `mcp` `agent`

#### `say` : durée d'affichage ou option `wait`
<!-- id: task-1797951211208-5 -->
`say` rend la main immédiatement ; renvoyer la durée d'affichage (ou accepter `wait: true`) permettrait à un agent d'enchaîner sans se marcher dessus.
Tags: `mcp`
<!-- priority: low -->

### Scripts Lua

#### Store persistant par script
<!-- id: task-1797951211208-6 -->
Un script comme `retour.lua` ne peut rien retenir d'un lancement à l'autre.
- [ ] Petit magasin clé/valeur JSON par script, dans `%APPDATA%\pooka\scripts\`
- [ ] Documenté dans le README du plugin Lua
Tags: `lua`

### Sécurité

#### Permissions par script Lua (http, hotkey, exec)
<!-- id: task-1797951211208-7 -->
Un `.lua` déposé dans `scripts/` peut appeler `http.get` sans borne. Demander une confirmation à la première utilisation d'une capacité sensible.
- [ ] Déclaration ou demande de permission par script
- [ ] Journal des appels sensibles
Tags: `lua` `sécurité`
<!-- priority: high -->
<!-- workload: hard -->

#### Secrets hors de config.yaml (DPAPI / Credential Manager)
<!-- id: task-1797951211208-8 -->
Le token Home Assistant et le mot de passe du bus Valkey sont en clair dans `config.yaml` : un script ou un plugin compromis peut les lire.
- [ ] Stockage des secrets dans le gestionnaire d'identifiants de l'OS
- [ ] `config.yaml` ne garde qu'une référence ; l'interface ne les affiche jamais
Tags: `sécurité`
<!-- priority: high -->
<!-- workload: hard -->

### Confort

#### « Viens au curseur » : move(to: "cursor")
<!-- id: task-1797951211208-9 -->
Rendre le compagnon plus expressif quand un agent veut signaler quelque chose maintenant.
- [ ] Position relative au curseur en MCP
- [ ] Entrée de menu et commande `pooka-app move cursor`
Tags: `ux`
<!-- priority: low -->

## In Progress

## Blocked

## Shipped

#### Résultat des boutons de show_card
<!-- id: task-1797951211208-2 -->
`show_card(actions: [...])` fermait la carte sans dire quel bouton était cliqué. Avec un `id`, une carte vivante à boutons reçoit `--reply` : le libellé cliqué y est écrit, ou rien quand la carte est fermée sans choix (× ou `update_card(remove)`). `card_result(id, timeout_seconds)` attend le clic (60 s par défaut) et répond une fois : le libellé, « fermée sans choix » ou « pas de clic à temps ». Testé sur un build de dev : clic « Oui » → `Oui`, retrait → « fermée sans choix », délai → « pas de clic à temps », nouveaux boutons repartent à zéro.
- [x] Exposer une réponse (handle + polling, ou notification MCP) quand un bouton est cliqué
- [x] Fermeture de la carte sans réponse = « pas de réponse », comme pour `ask`
Tags: `mcp` `agent`
<!-- assignee: hermes -->

#### Cartes vivantes : show_card avec id + update_card (checklist)
<!-- id: task-1797951211208-1 -->
Un agent montre son plan d'étapes et le met à jour au fil de l'eau. `show_card` avec `id` ouvre une carte vivante de la pile ; `update_card(id, …)` ne change que les champs donnés (titre, texte, `checklist`, boutons), `remove: true` la ferme. Ligne de commande : `card --id … --check … --check-done … --remove`. Testé sur un build de dev : 52 + 5 tests Rust, tsc, build vite, carte affichée, mise à jour et retirée via MCP.
- [x] `show_card` accepte un `id` réutilisable
- [x] Mise à jour d'une carte existante (titre, texte, cases à cocher) sans en recréer une
- [x] Test réel depuis Hermes (MCP)
Tags: `mcp` `agent`
<!-- priority: high -->
<!-- assignee: hermes -->
