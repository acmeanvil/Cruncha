# Independent hand calculations (standard formulas, typed from the reviewer's own knowledge of
# the cited standards/texts) against the expected values in the templates' first worked examples.
# usage: python3 -I handcalc.py
from math import *
rows=[]
def chk(tpl,what,mine,theirs,tol=0.01):
    rel=abs(mine-theirs)/abs(theirs) if theirs else abs(mine)
    rows.append((tpl,what,mine,theirs,rel,'ok' if rel<=tol else 'DIFF'))
# AISC 360 J3: 3/4 in bolt
Ab=pi*0.75**2/4
chk('structural.bolts.shearTension','phiRnv=0.75*54*Ab',0.75*54*Ab,17.9); chk('structural.bolts.shearTension','phiRnt=0.75*90*Ab',0.75*90*Ab,29.8)
# fillet weld 1/4 in x 10 in E70 LRFD
chk('structural.welds.filletStrength','0.75*0.6*70*0.707*0.25*10',0.75*0.6*70*0.25/sqrt(2)*10,55.68,0.001)
# F2 W14x159
E=29000;Fy=50
chk('structural.steel.flexureF2','phiMp=0.9*50*287/12',0.9*50*287/12,1080,0.006)
chk('structural.steel.flexureF2','Lp=1.76 ry sqrt(E/Fy)/12',1.76*4.00*sqrt(E/Fy)/12,14.1,0.006)
jc=19.7/(254*13.8); Lr=1.95*4.51*E/(0.7*Fy)*sqrt(jc+sqrt(jc**2+6.76*(0.7*Fy/E)**2))/12
chk('structural.steel.flexureF2','Lr (F2-6)',Lr,66.7,0.006)
# base plate DG1 Ex 2
A1=14*17; Pp=0.85*3*A1*min(sqrt(952/A1),2); m=(17-0.95*11.1)/2; n=(14-0.8*10.34)/2
X=min(4*11.1*10.34/(11.1+10.34)**2*728/(0.65*Pp),1); lam=min(2*sqrt(X)/(1+sqrt(1-X)),1); l=max(m,n,lam*sqrt(11.1*10.34)/4)
chk('structural.basePlates.concentric','phi Pp',0.65*Pp,788.97,0.003); chk('structural.basePlates.concentric','t_min',l*sqrt(2*728/(0.9*36*14*17)),1.40,0.003)
# bolted plate
rnv=54*Ab; lc_e=1.5-0.8125/2; lc_i=3-0.8125
re=min(rnv,2.4*0.75*0.5*58,1.2*lc_e*0.5*58); ri=min(rnv,2.4*0.75*0.5*58,1.2*lc_i*0.5*58)
chk('structural.boltedPlate.tension','bolts',0.75*2*(re+2*ri),107.35,0.001)
bp=4+4; dn=0.8125+0.0625
chk('structural.boltedPlate.tension','yield',0.9*36*bp*0.5,129.6,0.001); chk('structural.boltedPlate.tension','rupture',0.75*58*(bp-2*dn)*0.5,135.94,0.001)
Agv=2*(1.5+2*3)*0.5; Anv=Agv-2*2.5*dn*0.5; Ant=min((4-dn)*0.5,2*(2-dn/2)*0.5)
chk('structural.boltedPlate.tension','block shear',0.75*(min(0.6*58*Anv,0.6*36*Agv)+58*Ant),189.47,0.001)
# F11 bar
Sx=0.75*36/6; My=36*Sx; psi=12*6/0.75**2
chk('structural.ltb.rectBarF11','Mn inelastic',min((1.52-0.274*psi*36/29000)*My,1.5*My),239.1869,1e-5)
# ADM col
Fet=(pi**2*10100*107/48**2+3800*0.188)/(59.7+7.3); chk('structural.aluminum.compressionIBeam','lambda_t',pi*sqrt(10100/Fet),35.3,0.003)
# snow drift
g=0.13*40+14; hl=0.43*100**(1/3)*50**0.25-1.5; hw=0.75*(0.43*170**(1/3)*50**0.25-1.5)
chk('structural.snow.stepDrift','hd lee',hl,3.807,0.001); chk('structural.snow.stepDrift','hd wind',hw,3.625,0.001); chk('structural.snow.stepDrift','pd',hl*g,73.1,0.001)
# gust
zb=36; Iz=0.30*(33/zb)**(1/6); Lz=320*(zb/33)**(1/3); Q=sqrt(1/(1+0.63*((200+60)/Lz)**0.63))
chk('structural.wind.gustRigid','G',0.925*(1+1.7*3.4*Iz*Q)/(1+1.7*3.4*Iz),0.81127,0.002)
# Kzt
K1=0.95*0.5; Lh=2*266; K2=1-100/(4*Lh); K3=exp(-2.5*33/Lh); chk('structural.wind.topographicFactor','Kzt',(1+K1*K2*K3)**2,1.93,0.003)
# qz
Kz=2.01*(30/900)**(2/9.5); chk('structural.wind.velocityPressure','qz',0.00256*Kz*0.85*115**2,28.267,1e-4)
# seismic
Ta=0.028*60**0.8; chk('structural.seismic.baseShear','V',min(1.0/8,0.6/(Ta*8))*5000,506.24,1e-4)
# snow Ex.1
chk('structural.snow.roof','ps',0.7*30*(70-degrees(atan(8/12)))/40,19.07,0.003)
# beams (P=10kN, a=2, L=6, EI=2e7)
P=10e3;a=2;L=6;b=4;EI=2e7
chk('structural.beams.proppedPointLoad','R_A',P*b*b*(2*L+a)/(2*L**3)/1e3,5.1851852,1e-7)
chk('structural.beams.proppedPointLoad','y_P mm',P*a*a*b**3*(3*L+a)/(12*EI*L**3)*1e3,0.98765432,1e-7)
chk('structural.beams.fixedPointLoad','M_A',-P*a*b*b/L**2/1e3,-8.8888889,1e-7)
chk('structural.beams.fixedPointLoad','y_max mm',2*P*b**3*a**2/(3*EI*(3*b+a)**2)*1e3,0.43537415,1e-7)
# Euler/Johnson Shigley 4-17 region
k=sqrt(96865.30/1103.288); lam=1500/k; l1=sqrt(2*pi**2*207e3/500)
chk('mechanical.columns.eulerJohnson','lambda_1',l1,90.4,0.001)
Pcr=pi**2*207e3*96865.30/1500**2/1e3 if lam>l1 else (500-(500*lam/(2*pi))**2/207e3)*1103.288/1e3
chk('mechanical.columns.eulerJohnson','Pcr kN',Pcr,88,0.001)
# shaft Ex 7-2
A=sqrt(4*(1.7*3651)**2); B=sqrt(3*(1.5*3240)**2)
chk('mechanical.shaftDesign.diameter','d Goodman',(16*1.5/pi*(A/27000+B/68000))**(1/3),1.65,0.003)
# shaft Ex 7-1
sa=1.58*32*1260/(pi*1.1**3); tm=1.37*16*1100/(pi*1.1**3); sm=sqrt(3)*tm
chk('mechanical.shaftDesign.factorOfSafety','n Goodman',1/(sa/29300+sm/105000),1.626,0.001)
chk('mechanical.shaftDesign.factorOfSafety','n_y',82000/sqrt(sa**2+3*tm**2),4.50,0.002)
# press fit, same material solid shaft: p = E delta/(2 d^3) (do^2-d^2)(d^2)/(do^2)  -> Shigley 7-40
p=207e3*0.05/(2*50**3)*((100**2-50**2)*(50**2))/(100**2)
chk('mechanical.interferenceFits.pressFit','p_max MPa (Eq. 7-40)',p,77.625,1e-6)
chk('mechanical.interferenceFits.pressFit','T_cap N·m',pi/2*0.12*(p*20/50)*60*50**2/1e3,877.91807,1e-6)
# spring Ex 10-1
d=0.037;D=0.4375-d;C=D/d;KB=(4*C+2)/(4*C-3);Sut=201/d**0.145
chk('mechanical.compressionSprings.static','k',d**4*11.85e6/(8*D**3*10.5),4.13,0.005)
chk('mechanical.compressionSprings.static','F at Ssy',0.45*Sut*1e3*pi*d**3/(8*KB*D),6.46,0.005)
# surge frequency of the by-hand case (d .105, OD .9, Na 8): f = 0.5 sqrt(k g / W)
d=0.105;D=0.795;k=d**4*11.75e6/(8*D**3*8);W=pi**2*d*d*D*8*0.284/4
chk('mechanical.compressionSprings.static','f_n Hz (test 3)',0.5*sqrt(k*386.088/W),295.37479,1e-4)
# torsion spring Ex 10-8
d=0.072;D=0.59375-d;C=D/d;Ki=(4*C*C-C-1)/(4*C*(C-1));Na=4.25+2/(3*pi*D)
chk('mechanical.torsionSprings.helical','k per turn',d**4*28.5e6/(10.8*D*Na),29.18,0.015)
chk('mechanical.torsionSprings.helical','M_y',pi*d**3*0.78*201e3/d**0.145/(32*Ki),7.546,0.015)
# bearing Ex 11-4
Fe=0.56*500+1.527*400; L10=(7900/Fe)**3*1e6
chk('mechanical.rollingBearings.life','L10h',L10/(720*60),16150,0.001)
xD=10000*720*60/1e6; chk('mechanical.rollingBearings.life','C_req',Fe*(xD/(0.02+4.439*log(1/0.9)**(1/1.483)))**(1/3),6749,0.001)
# Petroff
n=10; Pu=5000/(0.1*0.08); f=2*pi**2*0.05*n/Pu*(50/0.05); T=f*5000*0.05
chk('mechanical.journalBearings.petroff','f',f,0.0158,0.003); chk('mechanical.journalBearings.petroff','H W',2*pi*T*n,248,0.003)
# torispherical
M=(3+sqrt(40/4))/4; chk('mechanical.pressureHeads.torispherical','t',200*40*M/(2*13750-0.2*200),0.45,0.003)
# Lame
chk('mechanical.pressureVessels.thickCylinder','hoop at bore',10*(150**2+100**2)/(150**2-100**2),26,1e-6)
# VDI torque
d2=12-0.649519*1.75; chk('mechanical.boltTorque.simple','M_A',64.8*(0.16*1.75+0.58*d2*0.10+(16.63+13.5)/4*0.10),108,0.02)
# bolted joint Ex 8-4
Ad=pi*0.625**2/4; lt=1.5-0.75; kb=Ad*0.226*30e3/(Ad*lt+0.226*0.75)
km=0.5774*pi*14e3*0.625/(2*log(5*(0.5774*1.5+0.5*0.625)/(0.5774*1.5+2.5*0.625)))
chk('mechanical.boltedJoint.tension','k_b',kb,5210,0.004); chk('mechanical.boltedJoint.tension','k_m (Eq. 8-22)',km,8950,0.004)
Cj=kb/(kb+km); Fi=0.75*0.226*85; chk('mechanical.boltedJoint.tension','n_L',(85*0.226-Fi)/(Cj*6),2.18,0.004)
# AGMA Ex 14-4
dP=1.7; V=pi*dP*1800/12; Wt=33000*4/V; Bq=0.25*6**(2/3); Aq=50+56*(1-Bq); Kv=((Aq+sqrt(V))/Aq)**Bq
chk('mechanical.gearRating.agma','W_t',Wt,164.8,0.001); chk('mechanical.gearRating.agma','K_v',Kv,1.377,0.001)
Ks=1.192*(1.5*sqrt(0.303)/10)**0.0535; Cpf=1.5/(10*dP)-0.0375+0.0125*1.5; Cma=0.127+0.0158*1.5-0.930e-4*1.5**2; Km=1+Cpf+Cma
chk('mechanical.gearRating.agma','sigma_P',Wt*Kv*Ks*10/1.5*Km/0.30,6417,0.007)
# worm Ex 15-3
D=24*0.78539816/pi; lam=atan(0.78539816/(pi*3)); VW=pi*3*1800/12; Vs=VW/cos(lam); f=0.103*exp(-0.110*Vs**0.450)+0.012
eW=(cos(radians(14.5))-f*tan(lam))/(cos(radians(14.5))+f/tan(lam)); VG=pi*D*75/12
chk('mechanical.wormGears.agma','V_s',Vs,1419,0.004); chk('mechanical.wormGears.agma','e_W',eW,0.818,0.004)
chk('mechanical.wormGears.agma','W_tG',33000*1*3*1.25/(VG*eW),1284,0.004)
chk('mechanical.wormGears.agma','W_t,all',1000*D**0.8*2*0.823*(13.31*Vs**-0.571),1456,0.006)
# power screw Ex 8-1
dm=32-2; l=8; Tc=6.4*0.08*40/2  # collar friction, Shigley Eq. 8-6
chk('mechanical.powerScrews.torque','T_raise + collar',6.4*dm/2*(l+pi*0.08*dm)/(pi*dm-0.08*l)+Tc,26.18,0.001)
chk('mechanical.powerScrews.torque','T_lower + collar',6.4*dm/2*(pi*0.08*dm-l)/(pi*dm+0.08*l)+Tc,9.77,0.001)
# weld
chk('mechanical.weldCapacity.fillet','F_all=0.3*70*0.707*0.375*4',0.30*70*0.375/sqrt(2)*4,22.2739,1e-5)
# fatigue Ex 6-10
sa=1.85*4.53; chk('mechanical.fatigue.fluctuating','n Goodman (axial sa/0.85, Eq. 6-55)',1/(sa/0.85/39.882+sa/100),3.02,0.003)
# Hertz spheres
a=(3*1/8*2*(1-0.292**2)/207e3/(2/30))**(1/3); chk('mechanical.hertzContact.spheres','p_max MPa',3*1/(2*pi*a*a),352,0.004)
w=max(len(r[0]) for r in rows)
for r in rows: print(f'{r[0]:{w}s} | {r[1]:34s} | mine {r[2]:12.6g} | template {r[3]:12.6g} | {r[4]*100:7.3f}% | {r[5]}')
print(sum(r[5]=='ok' for r in rows),'of',len(rows),'agree')
