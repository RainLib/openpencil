import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

export function inkToRight(png,width,lineCount) {
  // At 100% zoom and DPR 2 this crop starts 8 px left/above the box.
  // Sample achromatic white ink away from selection handles and the blue tag.
  const image=screenPng(png), origin=16, right=[];
  const handleRows=[0,lineCount*19/2,lineCount*19];
  for(let line=0;line<lineCount;line++){
    let maxX=-1, exteriorPixels=0;
    const top=Math.max(5,line*19+4), bottom=Math.min(lineCount*19-5,line*19+18);
    for(let y=origin+top*2;y<origin+bottom*2;y++){
      if(handleRows.some(h=>Math.abs(h-(y-origin)/2)<=4))continue;
      for(let x=origin;x<image.width;x++){
        const p=image.pixel(x,y);
        if(Math.min(...p)<=160||Math.max(...p)-Math.min(...p)>=24)continue;
        maxX=Math.max(x,maxX);
        if(x>origin+width*2+2)exteriorPixels++;
      }
    }
    right.push({lastInkFromLeft:maxX<0?null:(maxX+1-origin)/2,exteriorPixels});
  }
  return right;
}
