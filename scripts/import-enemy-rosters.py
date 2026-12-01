#!/usr/bin/env python3
"""Validate and import revision-two enemy pairs with their authored registration."""
import argparse
import hashlib
import json
import struct
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--source', type=Path, default=Path.home() / 'Downloads/assets/v2/handoffs')
parser.add_argument('--check', action='store_true')
args = parser.parse_args()
dest = Path(__file__).resolve().parents[1] / 'app/assets/combat'
outputs = {}
catalogue = {}
migrations = {}
for folder in sorted(args.source.glob('*_enemy_roster_revision_2')):
    manifest = json.loads((folder / 'enemy_manifest.json').read_text())
    biome = manifest['biome']
    enemies = {e['id']: e for e in manifest['enemies']}
    assert len(enemies) == len(manifest['enemies']) == 30
    assert all(sum(e['tier'] == tier for e in enemies.values()) == 6 for tier in range(1, 6))
    map_path = next(p for p in folder.rglob('*.json') if p.name in ('replacement_map.json', 'replacement_mapping.json'))
    mapping = json.loads(map_path.read_text())
    mapping = mapping if isinstance(mapping, list) else mapping.get('entries', mapping.get('replacements'))
    aliases = {e.get('previous_id', e.get('old_id')): e.get('replacement_id', e.get('new_id')) for e in mapping}
    previous = json.loads((args.source / f'{biome}_enemy_roster/enemy_manifest.json').read_text())['enemies']
    assert len(aliases) == 30 and set(aliases) == {e['id'] for e in previous}
    assert set(aliases.values()) == set(enemies)
    migrations[biome] = aliases
    entries = []
    # Preserve encounter slot order: the same seed now selects its mapped replacement.
    for old in previous:
        enemy = enemies[aliases[old['id']]]
        assert enemy['tier'] == old['tier']
        frames = {}
        assert set(enemy['states']) == {'normal', 'hit'}
        for state, frame in enemy['states'].items():
            source = folder / frame['path']
            data = source.read_bytes()
            assert hashlib.sha256(data).hexdigest() == frame['sha256'], source
            assert list(struct.unpack('>II', data[16:24])) == frame['size_px'], source
            target = Path('rosters') / biome / source.name
            outputs[target] = data
            frames[state] = dict(file=str(target), width=frame['size_px'][0], height=frame['size_px'][1], anchor=frame['anchor_px'])
        entry = dict(id=enemy['id'], name=enemy['name'], tier=enemy['tier'], danger='art-tier-'+str(enemy['tier']),
                     **frames['normal'], hit=frames['hit'], bounds=enemy['stable_visual_bounds_from_ground_px'])
        for key in ('presentation', 'hover_clearance_px', 'label_anchor_from_ground_px', 'impact_anchor_from_ground_px', 'support_probe', 'family', 'strain'):
            if key in enemy: entry[key] = enemy[key]
        entry['immersion'] = ('magma' if biome == 'volcano' and enemy['id'] in {
            'crust_skate', 'fissure_eel', 'crucible_borer', 'rift_hunter', 'pyrohydra', 'deep_crucible', 'obsidian_sleeper'
        } else 'sand' if biome == 'desert' and enemy['id'] in {'dune_devourer', 'the_below'} else None)
        entries.append(entry)
    catalogue[biome] = entries
    outputs[Path('rosters') / biome / 'source_manifest.json'] = (folder / 'enemy_manifest.json').read_bytes()
assert len(catalogue) == 14
previous_numbers = json.loads((dest / 'roster_revision_1_entry_ids.json').read_text())
outputs[Path('../bestiary/entry_ids.json')] = (json.dumps([[b, migrations[b][old]] for b, old in previous_numbers], indent=2)+'\n').encode()
outputs[Path('enemies.json')] = (json.dumps(catalogue, indent=2)+'\n').encode()
outputs[Path('roster_revision_2_map.json')] = (json.dumps(migrations, indent=2)+'\n').encode()
# Validate every handoff before changing any bundled files.
for path, data in outputs.items():
    target = dest / path
    if args.check:
        assert target.read_bytes() == data, target
    else:
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
for stale in (dest / 'rosters').glob('*/*.png'):
    if stale.relative_to(dest) not in outputs:
        assert not args.check, f'Stale runtime asset: {stale}'
        stale.unlink()
print(f'{"Checked" if args.check else "Imported"} 420 enemies / 840 registered PNGs, 14 complete replacement maps.')
