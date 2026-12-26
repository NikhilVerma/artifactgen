"""Shot lists for the forest floor kinds: forest_shots.py out.json [names...]"""
import json,sys
L={"sun_height":38,"sun_turn":-60,"exposure":12.9,"hdri":"rainforest_trail"}
G={"organic":1.0,"wet":0.35,"size":1.4,"mesh_cells":350,"fibres":0.25,"clods":0.12}
def shot(name,plants,dist,target,pitch,seed=3,radius=.35,light={},**k):
    lay=[{"plant":dict(p),"amount":a} for p,a in plants]
    return {"name":name,"show_rock":False,"ground":G,"site":{"radius":radius,"shade":.8,"moisture":.7,"gaps":-.6,"seed":seed},"cover":lay,"light":{**L,**light},"cam":{"dist":dist,"target":[0,target,0],"pitch":pitch,"fstop":11,"lens":60,"on":0,**k}}
leaf=({"species":"LeafLitter","varied":True},1.0); moss=({"species":"FeatherMoss"},.6); twig=({"species":"Twigs"},.4); need=({"species":"Needles"},1.0)
bed=({"species":"FeatherMoss"},1.0); few=({"species":"LeafLitter","varied":True},.35)
def fun(k,**o): return ({"species":"Mushroom","fungus":k,**o},.45)
def cone(k,**o): return ({"species":"Cones","cone":k,**o},.45)
S=[shot("bolete",[fun("PennyBun"),bed,leaf,twig],.5,.05,14),
 shot("flyagaric",[fun("FlyAgaric"),bed,leaf,twig],.62,.065,16),
 shot("chanterelle",[fun("Chanterelle"),bed,few],.32,.025,24),
 shot("bonnet",[fun("Bonnet"),bed,few],.32,.04,8),
 shot("sulphur",[fun("SulphurTuft"),bed,leaf],.36,.035,22),
 shot("parasol",[fun("Parasol"),bed,leaf,twig],.8,.1,12),
 shot("pine",[cone("Pine"),need,twig],.24,.015,46),
 shot("spruce",[cone("Spruce"),need,twig],.34,.012,55),
 shot("larch",[cone("Larch"),need,twig],.19,.01,58)]
want=sys.argv[2:]
json.dump([s for s in S if not want or s["name"] in want],open(sys.argv[1],"w"),indent=1)
