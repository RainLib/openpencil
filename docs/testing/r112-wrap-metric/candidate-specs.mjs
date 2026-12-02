// Raw line bytes from R112's integer holds. A visible trailing space is
// not inferred from the PNG. Its ownership agrees with the shaped ranges.
// At W88 hyphen and W92 spaced, deliberately keep legacy ordinary wrapping.
export const r112Matrix = [
  {id:'sentence16',text:'Text for alignment',ranges:{
    68:['Text for ','alignme','nt'],69:['Text for ','alignmen','t'],
    74:['Text for ','alignmen','t'],75:['Text for ','alignment'],
  }},
  {id:'alignment16',text:'alignment',widths:[67.99,68,68.01,69,73.99,75,74],ranges:{
    67.99:['alignme','nt'],68:['alignme','nt'],68.01:['alignmen','t'],69:['alignmen','t'],
    73.99:['alignmen','t'],74:['alignmen','t'],75:['alignment'],
  }},
  {id:'x16',text:'X alignment',ranges:{68:['X alignm','ent']}},
  {id:'one-cluster16',text:'Go alignment',widths:[35,38,39,38.01],ranges:{
    35:['Go ','alig','nme','nt'],38:['Go ','align','men','t'],
    38.01:['Go al','ignm','ent'],39:['Go al','ignm','ent'],
  }},
  {id:'another-word16',text:'Go occupation',ranges:{
    48:['Go oc','cupati','on'],60:['Go occ','upation'],69:['Go occu','pation'],
    75:['Go ','occupatio','n'],80:['Go ','occupatio','n'],88:['Go ','occupation'],
  }},
  {id:'hyphen16',text:'re-alignment',ranges:{68:['re-align','ment'],88:['re-alignment']}},
  {id:'spaced16',text:'Studio notes',ranges:{72:['Studio ','notes'],92:['Studio notes']}},
  {id:'alignment24',text:'alignment',size:24,widths:[103,103.01,104,111,112],ranges:{
    103:['alignme','nt'],103.01:['alignmen','t'],104:['alignmen','t'],111:['alignmen','t'],112:['alignment'],
  }},
].map(s=>({...s,widths:s.widths??Object.keys(s.ranges).map(Number)}));
