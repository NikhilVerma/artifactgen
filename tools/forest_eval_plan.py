"""Writes the plan that asset_eval.py reads for mushrooms and cones. Run from the project folder."""
import json
R='references/photos/'; O='out/forest/'
P={
"penny bun":{"about":"penny bun mushrooms (Boletus edulis) growing on a forest floor","refs":[R+f'bolete_{i}.jpg' for i in (1,2,3)],"real":[R+'bolete_4.jpg'],"ours":[O+'bolete.png']},
"fly agaric":{"about":"fly agaric mushrooms (Amanita muscaria)","refs":[R+f'flyagaric_{i}.jpg' for i in (0,3,5)],"real":[R+'flyagaric_2.jpg'],"ours":[O+'flyagaric.png']},
"chanterelle":{"about":"chanterelles (Cantharellus cibarius)","refs":[R+f'chanterelle_{i}.jpg' for i in (1,2,4)],"real":[R+'chanterelle_0.jpg'],"ours":[O+'chanterelle.png']},
"sulphur tuft":{"about":"sulphur tuft mushrooms (Hypholoma fasciculare) in a clump","refs":[R+f'sulphurtuft_{i}.jpg' for i in (1,3,5)],"real":[R+'sulphurtuft_4.jpg'],"ours":[O+'sulphur.png']},
"parasol":{"about":"parasol mushrooms (Macrolepiota procera)","refs":[R+f'parasol_{i}.jpg' for i in (0,2,3)],"real":[R+'parasol_4.jpg'],"ours":[O+'parasol.png']},
"cones":{"about":"dry fallen or hanging conifer cones (pine, spruce, larch)","refs":[R+f for f in ('larchc_0.jpg','needles_1.jpg','pinecone_0.jpg')],"real":[R+'larchcone_2.jpg',R+'fircone_4.jpg'],"ours":[O+'pine.png',O+'spruce.png',O+'larch.png']},
}
json.dump(P,open('shots/forest_eval.json','w'),indent=1)
