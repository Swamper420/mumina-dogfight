# blend objects -> npz of triangles (world orientation, own origin)
import bpy,sys,numpy as np
from collections import OrderedDict
bpy.ops.wm.open_mainfile(filepath=sys.argv[1],use_scripts=False)
out=sys.argv[2]
dg=bpy.context.evaluated_depsgraph_get()
for spec in sys.argv[3:]:
    name,objs=spec.split('=');objs=objs.split(',')
    V=[];N=[];M=[]
    base=bpy.data.objects[objs[0]].matrix_world.translation.copy()
    for on in objs:
        o=bpy.data.objects[on].evaluated_get(dg);me=o.to_mesh();me.calc_loop_triangles()
        mw=o.matrix_world;nm=mw.to_3x3().inverted().transposed()
        flip=mw.to_3x3().determinant()<0
        cn=me.corner_normals
        for t in me.loop_triangles:
            ls=list(t.loops)
            if flip: ls.reverse()
            for l in ls:
                V.append(list(mw@me.vertices[me.loops[l].vertex_index].co-base));N.append(list((nm@cn[l].vector).normalized()))
            m=o.data.materials[t.material_index] if len(o.data.materials) else None
            M.append(m.name.split('.')[0] if m else 'gray')
    V=np.array(V,dtype=np.float32);N=np.array(N,dtype=np.float32)
    print(name,len(M),V.min(0),V.max(0),sorted(set(M)))
    np.savez(f'{out}/{name}.npz',v=V,n=N,m=np.array(M))
