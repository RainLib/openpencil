import {matrix} from './matrix.mjs';

// Transcriptions from the Pen pixel clips. A visually trailing space is
// not asserted. The input string and authored fields are checked separately.
export function penLines(id,width) {
  if(width===null)return [matrix.find(spec=>spec.id===id.replace(/-warm$/,''))?.text];
  const alignment=width>=75?['alignment']:width>=69?['alignmen','t']:['alignme','nt'];
  switch(id){
    case 'sentence':return ['Text for',...alignment];
    case 'word':return alignment;
    case 'prefix':return ['X alignm','ent'];
    case 'spaced':return ['Studio','notes'];
    case 'hyphen':return width===68?['re-align','ment']:['re-','alignment'];
    default:throw Error('no verified Pen lines for '+id);
  }
}

// A proposed wrap candidate must match the observed plain alphanumeric
// cases, while leaving ordinary OpenPencil wrapping (including R29's
// intentional spill tolerance) unchanged. The hyphen lane is diagnostic.
export function candidateLines(id,width) {
  if(width===null)return penLines(id,width);
  if(id==='spaced')return width===72?['Studio','notes']:['Studio notes'];
  if(id==='hyphen')return null;
  return penLines(id,width);
}
