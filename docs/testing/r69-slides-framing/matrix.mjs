import {readFileSync} from 'node:fs';
import {draft,palette} from '../r48-deck-fallback/matrix.mjs';

export {palette};
export const portraitFixture=new URL('./portrait.op',import.meta.url);
export const sizes={wide:[1298,1029,2],narrow:[820,900,2],holdout:[1044,765,2]};
export function framingDraft(shape) {
  const spec=draft('east');
  if(shape==='portrait') {
    const {children}=JSON.parse(readFileSync(portraitFixture)).pages[0];
    spec.boards=Object.fromEntries(children.map(n=>[n.name.at(-1),[n.x,n.y,n.width,n.height]]));
  }
  return spec;
}
