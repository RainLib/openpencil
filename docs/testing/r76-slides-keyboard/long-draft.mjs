import {readFileSync} from 'node:fs';

export const extraFill='#D9A545';
export const longFixture=new URL('./long.op',import.meta.url);

export function append(spec) {
  const {children}=JSON.parse(readFileSync(longFixture,'utf8')).pages[0];
  for(const {name,x,y,width,height} of children.slice(3)) {
    const id=name.at(-1);
    spec.order.push(id);
    spec.boards[id]=[x,y,width,height];
  }
  return spec;
}
