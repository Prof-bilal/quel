#version 330 core
in vec2 uv;
out vec4 outColor;
uniform vec3 wool;
uniform vec4 parts;
uniform vec4 motion; // yaw, time, mood, activity
vec3 ro,rd,n,albedo;
float closest=30.,fiber=0.;
const vec3 ink=vec3(.105,.083,.135), orange=vec3(1.,.49,.11),gold=vec3(1.,.77,.33);
mat2 turn(float a){return mat2(cos(a),sin(a),-sin(a),cos(a));}
// Orthographic ray intersection in each part's local coordinates.
void oval(vec3 p,vec3 r,vec3 color,float tilt,float felt){
 vec3 o=ro-p,d=rd;
 mat2 m=turn(tilt);
 o.xy=m*o.xy; d.xy=m*d.xy;
 o/=r; d/=r;
 float a=dot(d,d),b=dot(d,o),h=b*b-a*(dot(o,o)-1.);
 if(h<=0.)return;
 float t=(-b-sqrt(h))/a;
 if(t>=closest)return;
 closest=t;
 n=normalize((o+d*t)/r);
 n.xy=transpose(m)*n.xy;
 albedo=color; fiber=felt;
}
void part(vec3 p,vec3 r,vec3 c){oval(p,r,c,0.,0.);}
float noise(vec3 p){p=fract(p*.1031);p+=dot(p,p.yzx+33.33);return fract((p.x+p.y)*p.z);}
void main(){
 float t=motion.y,yaw=motion.x;
 vec2 xy=uv*1.05;
 xy.y-=.04*sin(t*2.1)+motion.w*.035*sin(8.*t);
 float sx=parts.x==2.?.85:parts.x==3.?1.17:1.;
 float sy=parts.x==2.?1.1:parts.x==3.?.79:1.;
 ro=vec3(xy,3.);rd=vec3(0,0,-1);
 ro.xz=turn(yaw)*ro.xz;rd.xz=turn(yaw)*rd.xz;
 ro/=vec3(sx,sy,1.);rd/=vec3(sx,sy,1.);
 float blink=motion.z==2.?.2:1.-.91*pow(max(0.,cos(t*1.5+2.)),120.);
 oval(vec3(0,.02,0),vec3(.605,parts.x==1.?.61:.736,.56),wool,0.,1.);
 if(parts.x!=1.){
 for(int j=-1;j<=1;j++){
 float f=float(j);
 oval(vec3(.327*f,-.42+.03*cos(t*2.+f),0.),vec3(.262,.30,.415-.075*abs(f)),wool,0.,1.);
 }}
 for(int i=-1;i<=1;i+=2){
 float s=float(i);
 oval(vec3(.63*s,-.14,.085),vec3(.243,.135,.144),wool,s*(.48+.15*sin(t*2.)+motion.w*.6),1.);
 float y=.131+(motion.z==1.?.055*s:0.);
 part(vec3(.182*s,y,.54),vec3(.064,.102*blink,.04),ink);
 if(blink>.7)part(vec3(.182*s-.015,y+.037,.578),vec3(.017),vec3(1.));
 part(vec3(.30*s,-.019,.485),vec3(.083,.043,.023),vec3(1.,.48,.52));
 if(parts.y==1.){
 part(vec3(.593*s,.125,0.),vec3(.132,.211,.195),ink);
 part(vec3(.673*s,.125,.075),vec3(.068,.14,.123),gold);
 }
 if(parts.z>0.){
 float d=parts.z==2.?.19:.13;
 part(vec3(s*.205,.13,.574),vec3(d,d,.158),parts.z==2.?orange:ink);
 part(vec3(s*.205,.13,.62),vec3(d*.81,d*.81,.122),vec3(.13,.21,.29));
 oval(vec3(s*.205-.033,.165,.744),vec3(.05,.021,.01),vec3(.62,.85,.94),-.7,0.);
 }
 }
 for(int i=-3;i<=3;i++){float x=float(i)*.024;part(vec3(x,-.048+7.*x*x,.558),vec3(.018),ink);}
 if(parts.z>0.)part(vec3(0,.13,.59),vec3(.115,.027,.03),ink);
 if(parts.y==1.){
 part(vec3(0,.6,0.),vec3(.45,.182,.13),ink);
 oval(vec3(.467,-.053,.451),vec3(.24,.022,.028),ink,-.42,0.);
 part(vec3(.286,-.127,.52),vec3(.094,.045,.054),orange);
 }
 if(parts.y>=2.){
 part(vec3(0,.487,0.),vec3(.60,.314,.546),orange);
 part(vec3(0,.428,.138),vec3(.642,.074,.58),gold);
 if(parts.y==2.)part(vec3(0,.594,.3),vec3(.07,.211,.184),gold);
 else oval(vec3(.07,.82,0.),vec3(.129),gold,0.,1.);
 }
 if(parts.w==1.){
 oval(vec3(-.62,-.185,.46),vec3(.058,.317,.042),gold,.21,0.);
 part(vec3(-.67,.09,.46),vec3(.135,.127,.042),orange);
 part(vec3(-.67,.153,.5),vec3(.068,.078,.03),ink);
 oval(vec3(-.62,-.226,.52),vec3(.119,.113,.086),wool,0.,1.);
 }
 if(parts.w==2.){
 for(int i=-6;i<=6;i++){
 float y=float(i)*.037;
 part(vec3(.287,-.307+y,.542),vec3(.251,.064,.038),orange);
 part(vec3(.287,-.307+y,.582),vec3(.21,.039,.023),vec3(1.,.95,.83));
 if(i%3==0)part(vec3(.28,-.307+y,.611),vec3(.13,.012,.01),i==6?ink:orange);
 }}
 if(closest>20.)discard;
 vec3 pos=ro+closest*rd;
 float grain=noise(floor(pos*149.))-.5;
 vec3 light=normalize(vec3(-.6,.87,.81));
 float diffuse=max(dot(n,light),0.);
 float rim=pow(1.-clamp(dot(n,-normalize(rd)),0.,1.),2.);
 vec3 c=albedo*(.725+.35*diffuse+.15*grain*fiber)+.12*rim+vec3(.045,.022,0.)*diffuse;
 outColor=vec4(c,1.);
}
