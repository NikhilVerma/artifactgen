"""Collect reference photos from Wikimedia Commons. Used only for comparison, never shipped in an asset."""
import json,urllib.request,urllib.parse,re,time,os,sys
OUT=os.path.join(os.path.dirname(__file__),"../references/photos"); os.makedirs(OUT,exist_ok=True)
Q={"granite":"granite boulder","sandstone":"sandstone boulder","limestone":"limestone boulder","basalt":"basalt rock boulder","slate":"slate rock outcrop","lichen_rock":"lichen covered boulder","crack":"cracked granite rock joint",
"ryegrass":"Lolium perenne","meadow_grass":"meadow grass closeup","lawn":"grass blades closeup","clover":"Trifolium repens leaves","plantain":"Plantago lanceolata plant","dandelion":"Taraxacum officinale rosette leaves",
"boxwood":"Buxus sempervirens shrub","lavender":"Lavandula angustifolia plant","fern":"Dryopteris filix-mas","heather":"Calluna vulgaris shrub","fescue":"Festuca glauca"}
UA={"User-Agent":"reference-image-collector/1.0"}
def get(u):
    for i in range(5):
        try: return urllib.request.urlopen(urllib.request.Request(u,headers=UA),timeout=60).read()
        except Exception as e: err=e; time.sleep(3*(i+1))
    raise err
meta={}
if len(sys.argv)>1: # key=query ... adds to what is there
    Q=dict(a.split('=',1) for a in sys.argv[1:]); meta=json.load(open(os.path.join(OUT,'credits.json')))
for k,q in Q.items():
    u="https://commons.wikimedia.org/w/api.php?"+urllib.parse.urlencode(dict(action="query",format="json",generator="search",gsrnamespace=6,gsrlimit=14,gsrsearch=q+" filetype:bitmap",prop="imageinfo",iiprop="url|extmetadata|size|mime",iiurlwidth=1280))
    n=0
    for t in range(12):
        r=json.loads(get(u))
        if "query" in r: break
        print(k,"busy, retry",t,flush=True); time.sleep(20)
    else: continue
    for p in sorted(r["query"]["pages"].values(),key=lambda p:p["index"]):
        i=p["imageinfo"][0]
        if i["mime"]!="image/jpeg" or i["width"]<1400: continue
        f=f"{k}_{n}.jpg"
        try: open(os.path.join(OUT,f),"wb").write(get(i["thumburl"]))
        except Exception as e: print("skip",f,e); continue
        m=i["extmetadata"]; g=lambda x:re.sub("<[^>]+>","",m.get(x,{}).get("value","")).strip()
        meta[f]=dict(title=p["title"],page=i["descriptionurl"],license=g("LicenseShortName"),author=g("Artist")[:120]); n+=1; time.sleep(.5)
        if n==6: break
    print(k,n,flush=True)
json.dump(meta,open(os.path.join(OUT,"credits.json"),"w"),indent=1)
