import {cases,controls} from '../r48-deck-fallback/matrix.mjs';

export function returnCases(name) {
  const controlsAtSize=controls(name);
  const split=controlsAtSize.find(c=>c.key==='blank-split-certified');
  return [
    split,
    controlsAtSize.find(c=>c.key==='blank-above'),
    {...cases(name).find(c=>c.key==='blank-half'),certify:true},
    {...split,key:'blank-split-closed',route:'top-closed'},
  ];
}
