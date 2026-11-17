#!/usr/bin/env python3
"""Import original flow art and renderer-neutral profiles; never modify handoffs."""
import hashlib, json, shutil, sys
from pathlib import Path
source=Path(sys.argv[1]); dest=Path(__file__).resolve().parents[1]/'app/assets/resonance_flow'
dest.mkdir(parents=True,exist_ok=True)
shared=source/'resonance_flow_hearth_reception'
profiles={}; hashes={}
def copy(path, name):
 data=path.read_bytes(); target=dest/name;target.parent.mkdir(parents=True,exist_ok=True);target.write_bytes(data);hashes[name]=hashlib.sha256(data).hexdigest()
for folder in [shared,*sorted(source.glob('*_resonance_flow'))]:
 profile=json.loads((folder/'flow_profile.json').read_text())
 for item in profile['sources']:
  biome=item['biome']; primitive={'forest':'forest_spore','crystal_cavern':'crystal_shard','clockwork_garden':'clockwork_tick'}.get(biome,biome+'_packet')
  profiles[biome]={'biome':biome,'tint':item['tint'],'packet':f'{biome}.png','drift':item.get('drift_amplitude_px',0.65 if biome=='forest' else 0),'cycles':item.get('drift_cycles',2),'trail_spacing':item.get('trail_spacing_parameter',0.018)}
  for ext in ['png','svg']: copy(folder/'assets'/f'{primitive}.{ext}',f'{biome}.{ext}')
  copy(folder/'flow_profile.json',f'profiles/{biome}.json')
for name in ['trail_mote','reception_broken_ring']:
 for ext in ['png','svg']: copy(shared/'assets'/f'{name}.{ext}',f'{name}.{ext}')
for stage in json.loads((shared/'flow_profile.json').read_text())['growth_bindings']:
 copy(shared/stage['emission_mask'],Path(stage['emission_mask']).name)
assert len(profiles)==14,profiles.keys()
(dest/'catalogue.json').write_text(json.dumps(profiles,indent=2)+'\n')
(dest/'SHA256SUMS.txt').write_text(''.join(f'{digest}  {name}\n' for name,digest in sorted(hashes.items())))
print(f'Imported {len(profiles)} biome profiles and {len(hashes)} original assets/profiles')
