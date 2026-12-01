"""Import original idle illumination assets and profiles without modifying pixels."""
import hashlib, json, pathlib, shutil, sys
source = pathlib.Path(sys.argv[1]) if len(sys.argv)>1 else pathlib.Path.home() / 'Downloads/assets/v2/handoffs'
target = pathlib.Path(__file__).resolve().parents[1]/'app/assets/idle_illumination'
profiles={}; hashes={}
for folder in sorted(source.glob('*_idle_illumination')):
    name=folder.name.removesuffix('_idle_illumination'); out=target/name; out.mkdir(parents=True,exist_ok=True)
    for sub in ('assets',):
        for f in (folder/sub).rglob('*.png'):
            dst=out/f.relative_to(folder);dst.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(f,dst)
            hashes[str(dst.relative_to(target))]=hashlib.sha256(dst.read_bytes()).hexdigest()
    for f in folder.glob('*.json'):shutil.copyfile(f,out/f.name)
    if name!='hearth':profiles[name]=json.loads((folder/'illumination_profile.json').read_text())
assert len(profiles)==14
(target/'catalogue.json').write_text(json.dumps(profiles,indent=2)+'\n')
(target/'sha256.json').write_text(json.dumps(hashes,indent=2)+'\n')
print(f'Imported {len(profiles)} biome profiles, Hearth, {len(hashes)} original PNGs')
