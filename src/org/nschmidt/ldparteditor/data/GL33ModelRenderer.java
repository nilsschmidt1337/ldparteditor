/* MIT - License

Copyright (c) 2012 - this year, Nils Schmidt

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"),
to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE
FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE. */
package org.nschmidt.ldparteditor.data;

import java.math.BigDecimal;
import java.util.ArrayList;
import java.util.Deque;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.SortedMap;
import java.util.SortedSet;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.locks.Lock;
import java.util.concurrent.locks.ReentrantLock;

import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL15;
import org.lwjgl.opengl.GL20;
import org.lwjgl.opengl.GL30;
import org.lwjgl.util.vector.Matrix4f;
import org.lwjgl.util.vector.Vector3f;
import org.lwjgl.util.vector.Vector4f;
import org.nschmidt.ldparteditor.composite.Composite3D;
import org.nschmidt.ldparteditor.enumtype.Colour;
import org.nschmidt.ldparteditor.enumtype.Threshold;
import org.nschmidt.ldparteditor.enumtype.View;
import org.nschmidt.ldparteditor.helper.EdgeData;
import org.nschmidt.ldparteditor.helper.LDPartEditorException;
import org.nschmidt.ldparteditor.helper.Manipulator;
import org.nschmidt.ldparteditor.helper.StudLogo;
import org.nschmidt.ldparteditor.helper.math.MathHelper;
import org.nschmidt.ldparteditor.helper.math.MatrixOperations;
import org.nschmidt.ldparteditor.helper.math.ThreadsafeHashMap;
import org.nschmidt.ldparteditor.logger.NLogger;
import org.nschmidt.ldparteditor.opengl.GLMatrixStack;
import org.nschmidt.ldparteditor.opengl.GLShader;
import org.nschmidt.ldparteditor.opengl.OpenGLRenderer;
import org.nschmidt.ldparteditor.opengl.OpenGLRenderer33;
import org.nschmidt.ldparteditor.shell.editor3d.toolitem.AddToolItem;
import org.nschmidt.ldparteditor.shell.editor3d.toolitem.LineThicknessToolItem;
import org.nschmidt.ldparteditor.shell.editor3d.toolitem.MiscToggleToolItem;

/**
 * New OpenGL 3.3 high performance render function for the model (VAO accelerated)
 */
public class GL33ModelRenderer {

    private static Set<String> filesWithLogo1 = new HashSet<>();
    private static Set<String> filesWithLogo2 = new HashSet<>();

    static {
        filesWithLogo1.add("STUD.DAT"); //$NON-NLS-1$
        filesWithLogo1.add("STUD.dat"); //$NON-NLS-1$
        filesWithLogo1.add("stud.dat"); //$NON-NLS-1$
        filesWithLogo2.add("STUD2.DAT"); //$NON-NLS-1$
        filesWithLogo2.add("STUD2.dat"); //$NON-NLS-1$
        filesWithLogo2.add("stud2.dat"); //$NON-NLS-1$
    }

    private final Composite3D c3d;
    private final OpenGLRenderer33 renderer;

    public GL33ModelRenderer(Composite3D c3d, OpenGLRenderer33 renderer) {
        this.c3d = c3d;
        this.renderer = renderer;
    }

    // FIXME needs concept implementation!
    // |
    // --v Here I try to use only one(!) VAO for the price of letting an asynchronous thread doing the buffer data generation!

    // This is super-fast!
    // However, TEXMAP/!LPE PNG will require a multi-VAO solution (all non-TEXMAP/PNG stuff can still be rendered with one VAO).

    private int vao;
    private int vbo;

    private int vaoLines;
    private int vboLines;

    private int vaoTempLines;
    private int vboTempLines;

    private int vaoVertices;
    private int vboVertices;

    private int vaoSelectionLines;
    private int vboSelectionLines;

    private int vaoCondlines;
    private int vboCondlines;
    private int vboCondlinesIndices;

    private int vaoCSG;
    private int vboCSG;

    private int vaoStudLogo1;
    private int vboStudLogo1;

    private int vaoStudLogo2;
    private int vboStudLogo2;

    private volatile Lock lock = new ReentrantLock();
    private static volatile Lock staticLock = new ReentrantLock();
    private static volatile AtomicInteger idGen = new AtomicInteger(0);
    private static volatile AtomicInteger idCount = new AtomicInteger(0);

    private static volatile CopyOnWriteArrayList<Integer> idList = new CopyOnWriteArrayList<>();
    private volatile AtomicBoolean calculateCSG = new AtomicBoolean(true);

    private volatile AtomicBoolean calculateCondlineControlPoints = new AtomicBoolean(true);
    private volatile SortedSet<Vertex> pureCondlineControlPoints = new TreeSet<>();
    private volatile float[] dataTriangles = null;
    private volatile float[] dataLines = new float[]{0f};
    private volatile float[][] dataHiQualityLines = new float[][]{{}};
    private volatile int[][] dataHiQualityLineIndices = new int[][]{{}};
    private volatile float[] dataTempLines = new float[]{0f};
    private volatile float[] dataVertices = null;
    private volatile float[] dataCondlines = new float[]{0f};
    private volatile float[] dataSelectionLines = new float[]{0f};
    private volatile float[] dataCSG = new float[]{0f};
    private volatile float[] dataSelectionCSG = new float[]{0f};
    private volatile int solidTriangleSize = 0;
    private volatile int transparentTriangleOffset = 0;
    private volatile int transparentTriangleSize = 0;
    private volatile int solidCSGsize = 0;
    private volatile int selectionCSGsize = 0;
    private volatile int transparentCSGoffset = 0;
    private volatile int transparentCSGsize = 0;
    private volatile int lineSize = 0;
    private volatile int tempLineSize = 0;
    private volatile int vertexSize = 0;
    private volatile int selectedVerticesSize = 0;
    private volatile int condlineSize = 0;
    private volatile int selectionSize = 0;

    private volatile List<GDataPNG> images = new ArrayList<>();
    private volatile List<GData2> distanceMeters = new ArrayList<>();
    private volatile List<GData3> protractors = new ArrayList<>();
    private volatile Map<GData, Vertex[]> sharedVertexMap = new HashMap<>();

    private volatile boolean usesCSG = false;
    private volatile boolean modifiedCSG = false;

    private volatile List<Matrix4f> stud1MatricesResult = new ArrayList<>();
    private volatile List<Matrix4f> stud2MatricesResult = new ArrayList<>();

    private volatile AtomicBoolean isRunning = new AtomicBoolean(true);

    public void init() {
        vao = GL30.glGenVertexArrays();
        vbo = GL15.glGenBuffers();
        GL30.glBindVertexArray(vao);
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vbo);

        GL20.glEnableVertexAttribArray(0);
        GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, 0);

        GL20.glEnableVertexAttribArray(1);
        GL20.glVertexAttribPointer(1, 3, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, 3 * 4l);

        GL20.glEnableVertexAttribArray(2);
        GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, (3 + 3) * 4l);

        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        GL30.glBindVertexArray(0);

        vaoCSG = GL30.glGenVertexArrays();
        vboCSG = GL15.glGenBuffers();
        GL30.glBindVertexArray(vaoCSG);
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboCSG);

        GL20.glEnableVertexAttribArray(0);
        GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, 0);

        GL20.glEnableVertexAttribArray(1);
        GL20.glVertexAttribPointer(1, 3, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, 3 * 4l);

        GL20.glEnableVertexAttribArray(2);
        GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, (3 + 3) * 4l);

        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        GL30.glBindVertexArray(0);

        vaoLines = GL30.glGenVertexArrays();
        vboLines = GL15.glGenBuffers();
        GL30.glBindVertexArray(vaoLines);
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboLines);

        GL20.glEnableVertexAttribArray(0);
        GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

        GL20.glEnableVertexAttribArray(2);
        GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        GL30.glBindVertexArray(0);

        vaoStudLogo1 = GL30.glGenVertexArrays();
        vboStudLogo1 = GL15.glGenBuffers();
        GL30.glBindVertexArray(vaoStudLogo1);
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboStudLogo1);
        GL15.glBufferData(GL15.GL_ARRAY_BUFFER, StudLogo.getStudLogoData1(), GL15.GL_STATIC_DRAW);

        GL20.glEnableVertexAttribArray(0);
        GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

        GL20.glEnableVertexAttribArray(2);
        GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        GL30.glBindVertexArray(0);

        vaoStudLogo2 = GL30.glGenVertexArrays();
        vboStudLogo2 = GL15.glGenBuffers();
        GL30.glBindVertexArray(vaoStudLogo2);
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboStudLogo2);
        GL15.glBufferData(GL15.GL_ARRAY_BUFFER, StudLogo.getStudLogoData2(), GL15.GL_STATIC_DRAW);

        GL20.glEnableVertexAttribArray(0);
        GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

        GL20.glEnableVertexAttribArray(2);
        GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        GL30.glBindVertexArray(0);

        vaoTempLines = GL30.glGenVertexArrays();
        vboTempLines = GL15.glGenBuffers();
        GL30.glBindVertexArray(vaoTempLines);
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboTempLines);

        GL20.glEnableVertexAttribArray(0);
        GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

        GL20.glEnableVertexAttribArray(2);
        GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        GL30.glBindVertexArray(0);

        vaoVertices = GL30.glGenVertexArrays();
        vboVertices = GL15.glGenBuffers();
        GL30.glBindVertexArray(vaoVertices);
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboVertices);

        GL20.glEnableVertexAttribArray(0);
        GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

        GL20.glEnableVertexAttribArray(2);
        GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        GL30.glBindVertexArray(0);

        vaoSelectionLines = GL30.glGenVertexArrays();
        vboSelectionLines = GL15.glGenBuffers();
        GL30.glBindVertexArray(vaoSelectionLines);
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboSelectionLines);

        GL20.glEnableVertexAttribArray(0);
        GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

        GL20.glEnableVertexAttribArray(2);
        GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        GL30.glBindVertexArray(0);

        vaoCondlines = GL30.glGenVertexArrays();
        vboCondlines = GL15.glGenBuffers();
        GL30.glBindVertexArray(vaoCondlines);
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboCondlines);

        GL20.glEnableVertexAttribArray(0);
        GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, 15 * 4, 0);
        GL20.glEnableVertexAttribArray(1);
        GL20.glVertexAttribPointer(1, 3, GL11.GL_FLOAT, false, 15 * 4, 3 * 4l);
        GL20.glEnableVertexAttribArray(2);
        GL20.glVertexAttribPointer(2, 3, GL11.GL_FLOAT, false, 15 * 4, 6 * 4l);
        GL20.glEnableVertexAttribArray(3);
        GL20.glVertexAttribPointer(3, 3, GL11.GL_FLOAT, false, 15 * 4, 9 * 4l);
        GL20.glEnableVertexAttribArray(4);
        GL20.glVertexAttribPointer(4, 3, GL11.GL_FLOAT, false, 15 * 4, 12 * 4l);

        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        GL30.glBindVertexArray(0);

        vboCondlinesIndices = GL15.glGenBuffers();
        GL30.glBindVertexArray(vaoCondlines);
        GL15.glBindBuffer(GL15.GL_ELEMENT_ARRAY_BUFFER, vboCondlinesIndices);

        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        GL30.glBindVertexArray(0);

        new Thread(this::renderThread).start();
    }

    private void renderThread() {

        float[] normal;

        final Vector4f nv = new Vector4f(0, 0, 0, 1f);
        final Matrix4f mm = new Matrix4f();
        Matrix4f.setIdentity(mm);

        final List<Float> dataLinesList = new ArrayList<>(1_000_000);
        final List<Integer> indicesLines = new ArrayList<>(1_000_000);
        final List<Float> dataCondlinesList = new ArrayList<>(1_000_000);
        final List<Integer> indicesCondlines = new ArrayList<>(1_000_000);
        final List<Float> dataTransparentLines = new ArrayList<>(10_000);
        final List<Integer> indicesTransparentLines = new ArrayList<>(10_000);
        final List<Float> dataTransparentCondlines = new ArrayList<>(10_000);
        final List<Integer> indicesTransparentCondlines = new ArrayList<>(10_000);

        final Set<GDataCSG> oldCsgData = new HashSet<>();
        final Set<GData> selectionSet = new HashSet<>();
        final Set<GData> hiddenSet = new HashSet<>();
        final List<GDataAndWinding> dataInOrder = new ArrayList<>();
        final Map<GData, Vertex[]> vertexMap = new HashMap<>();
        final Map<GData, Vertex[]> vertexMap2 = new HashMap<>();
        final Map<GData, float[]> normalMap = new HashMap<>();
        final ThreadsafeHashMap<GData1, Matrix4f> cacheViewByProjection = new ThreadsafeHashMap<>(1000);
        final Map<GData1, Matrix4f> matrixMap = new HashMap<>();
        final Integer myID = idGen.getAndIncrement();
        matrixMap.put(View.DUMMY_REFERENCE, View.ID);
        idList.add(myID);
        while (isRunning.get()) {

            boolean myTurn;
            try {
                myTurn = myID.equals(idList.get(idCount.get()));
            } catch (IndexOutOfBoundsException iob) {
                try {
                    Thread.sleep(10);
                } catch (InterruptedException ie) {
                    Thread.currentThread().interrupt();
                    throw new LDPartEditorException(ie);
                }
                continue;
            }

            if (!myTurn) {
                try {
                    Thread.sleep(10);
                } catch (InterruptedException ie) {
                    Thread.currentThread().interrupt();
                    throw new LDPartEditorException(ie);
                }
                continue;
            }

            final int renderMode = AddToolItem.isAddingCondlines() ? 6 : c3d.getRenderMode();

            // Skip render mode 5
            if (renderMode != 5) try {
                staticLock.lock();
                final boolean bfcMode = renderMode == 2 || renderMode == 3 || renderMode == 6;

                if (bfcMode) {
                    Colour.vertexSelectedTmpColourR = Colour.vertexSelectedBfcColourR;
                    Colour.vertexSelectedTmpColourG = Colour.vertexSelectedBfcColourG;
                    Colour.vertexSelectedTmpColourB = Colour.vertexSelectedBfcColourB;
                } else {
                    Colour.vertexSelectedTmpColourR = Colour.vertexSelectedColourR;
                    Colour.vertexSelectedTmpColourG = Colour.vertexSelectedColourG;
                    Colour.vertexSelectedTmpColourB = Colour.vertexSelectedColourB;
                }

                // First we have to get links to the sets from the model
                final DatFile df = c3d.getLockableDatFileReference();
                // Just to speed up things in some cases...
                if (df == null || !df.isDrawSelection()) {
                    continue; // static_lock.unlock(); on finally
                }
                final VertexManager vm = df.getVertexManager();
                final Lock maniLock = vm.getManifestationLock();
                final Set<GData> mainFileContent = vm.lineLinkedToVertices.keySet();
                // For the declared vertices, we have to use shallow copy
                maniLock.lock();
                final List<Vertex> vertices = new ArrayList<>(vm.vertexLinkedToPositionInFile.size());
                vertices.addAll(vm.vertexLinkedToPositionInFile.keySet());
                maniLock.unlock();
                // For the selected vertices we copy it without a lock
                final Set<Vertex> selectedVertices = new TreeSet<>(vm.selectedVertices);

                if (calculateCondlineControlPoints.compareAndSet(true, false)) {
                    CompletableFuture.runAsync( () -> {
                        final SortedSet<Vertex> tmpPureCondlineControlPoints = new TreeSet<>();
                        for (Vertex v : vertices) {
                            Set<VertexManifestation> manis = vm.vertexLinkedToPositionInFile.get(v);
                            if (manis != null) {
                                boolean pureControlPoint = true;
                                maniLock.lock();
                                for (VertexManifestation m : manis) {
                                    if (m.position() < 2 || m.gdata().type() != 5) {
                                        pureControlPoint = false;
                                        break;
                                    }
                                }
                                maniLock.unlock();
                                if (pureControlPoint) {
                                    tmpPureCondlineControlPoints.add(v);
                                }
                            }
                        }
                        pureCondlineControlPoints = tmpPureCondlineControlPoints;
                        calculateCondlineControlPoints.set(true);
                    });
                }

                // The links are sufficient
                final Set<GData> selectedData = vm.selectedData;
                final ThreadsafeHashMap<GData, Set<VertexInfo>> ltv = vm.lineLinkedToVertices;
                Set<Vertex> tmpSelectedVertices = null;
                SortedMap<Integer, List<Integer>> smoothVertexAdjacency = null;
                SortedMap<Vertex, Integer> smoothVertexIndmap = null;
                final Set<Vertex> hiddenVertices = vm.hiddenVertices;
                final ThreadsafeHashMap<GData2, Vertex[]> lines = vm.lines;
                final ThreadsafeHashMap<GData3, Vertex[]> triangles = vm.triangles;
                final ThreadsafeHashMap<GData4, Vertex[]> quads = vm.quads;
                final ThreadsafeHashMap<GData5, Vertex[]> condlines = vm.condlines;
                final List<GDataCSG> csgData = new ArrayList<>();
                final boolean drawStudLogo = c3d.isShowingLogo();
                final List<GDataPNG> pngImages = new ArrayList<>();
                final List<GData2> tmpDistanceMeters = new ArrayList<>();
                final List<GData3> tmpProtractors = new ArrayList<>();
                final Set<GData> dataToRemove = new HashSet<>(vertexMap.keySet());
                final boolean drawWireframe = renderMode == -1;

                // Build the list of the data from the datfile
                dataInOrder.clear();
                normalMap.clear();
                selectionSet.clear();
                hiddenSet.clear();
                cacheViewByProjection.clear();

                usesCSG = loadBFCinfo(
                        dataInOrder, csgData, vertexMap, matrixMap, df,
                        lines, triangles, quads, condlines, drawStudLogo,
                        pngImages, tmpDistanceMeters, tmpProtractors);

                final boolean smoothShading = c3d.isSmoothShading() && !drawWireframe;
                final Map<GData, Vector3f[]> vertexNormals;
                if (smoothShading) {
                    // MARK Calculate normals here...
                    vertexNormals = new HashMap<>();
                    final List<GDataAndWinding> data;
                    data = dataInOrder;
                    final Map<GData, Vector3f> surfaceNormals = new HashMap<>();
                    for (GDataAndWinding gw : data) {
                        final GData gd = gw.data;
                        Vector3f normalv = null;
                        if (gd.type() == 3) {
                            GData3 gd3 = (GData3) gd;
                            nv.x = gd3.xn;
                            nv.y = gd3.yn;
                            nv.z = gd3.zn;
                            nv.w = 1f;
                            Matrix4f loc = matrixMap.get(gd3.parent);
                            Matrix4f.transform(loc, nv, nv);
                            normalv = new Vector3f(nv.x, nv.y, nv.z);
                        } else if (gd.type() == 4) {
                            GData4 gd4 = (GData4) gd;
                            nv.x = gd4.xn;
                            nv.y = gd4.yn;
                            nv.z = gd4.zn;
                            nv.w = 1f;
                            Matrix4f loc = matrixMap.get(gd4.parent);
                            Matrix4f.transform(loc, nv, nv);
                            normalv = new Vector3f(nv.x, nv.y, nv.z);
                        }
                        if (normalv != null) {
                            // Flip the normal in case of determinant or INVERTNEXT
                            if (renderMode > 3 && renderMode < 6) {
                                if (!(gw.winding == BFC.CCW ^ gw.invertNext)) {
                                    normalv.negate();
                                }
                            } else if (!gw.negativeDeterminant) {
                                normalv.negate();
                            }
                            surfaceNormals.put(gd, normalv);
                        }
                    }
                    surfaceNormals.values().parallelStream().forEach(n -> {
                        if (n.lengthSquared() > 0f) n.normalise();
                    });
                    // Now calculate vertex normals (based on adjacent condlines)...
                    for (GDataAndWinding gw : data) {
                        final GData gd = gw.data;
                        final int t = gd.type();
                        if (t == 3) {
                            final Vector3f norm = surfaceNormals.get(gd);
                            final Vector3f[] normals = new Vector3f[]{new Vector3f(norm), new Vector3f(norm), new Vector3f(norm)};
                            vertexNormals.put(gd, normals);
                        } else if (t == 4) {
                            final Vector3f norm = surfaceNormals.get(gd);
                            final Vector3f[] normals = new Vector3f[]{new Vector3f(norm), new Vector3f(norm), new Vector3f(norm), new Vector3f(norm)};
                            vertexNormals.put(gd, normals);
                        }
                    }
                    for (GDataAndWinding gw : data) {
                        final GData gd = gw.data;
                        final int t = gd.type();
                        if (t > 2 && t < 5) {
                            final Vector3f[] normals = vertexNormals.get(gd);
                            final Vertex[] v = vertexMap.get(gd);
                            for (int i = 0; i < t; i++) {
                                final int j = (i + 1) % t;
                                if (vm.hasCondlineAndNoEdge(v[i], v[j])) {
                                    for (GData s : vm.linkedCommonFaces(v[i], v[j])) {
                                        if (s != gd) {
                                            if (vertexMap.get(s) != null && surfaceNormals.get(s) != null) for (Vertex w : vertexMap.get(s)) {
                                                if (w.equals(v[i])) {
                                                    Vector3f.add(normals[i], surfaceNormals.get(s), normals[i]);
                                                } else if (w.equals(v[j])) {
                                                    Vector3f.add(normals[j], surfaceNormals.get(s), normals[j]);
                                                }
                                            }
                                            break;
                                        }
                                    }
                                }
                            }
                            vertexNormals.put(gd, normals);
                        }
                    }
                    vertexNormals.values().parallelStream().forEach(normals -> {
                        for (Vector3f n : normals) if (n.lengthSquared() > 0f) n.normalise();
                    });
                } else {
                    vertexNormals = null;
                }

                // CSG Selection
                int csgSelectionVertexSize = 0;
                final float[] tmpCsgSelectionData;
                GDataCSG.selectionLock.lock();
                try {
                    int csgSelectionIndex = 0;
                    Set<GData3> selection = GDataCSG.getSelectionData(df);
                    csgSelectionVertexSize += selection.size() * 6;
                    tmpCsgSelectionData = new float[csgSelectionVertexSize * 7];
                    for (GData3 gd3 : selection) {
                        pointAt7(0, gd3.x1, gd3.y1, gd3.z1, tmpCsgSelectionData, csgSelectionIndex);
                        pointAt7(1, gd3.x2, gd3.y2, gd3.z2, tmpCsgSelectionData, csgSelectionIndex);
                        pointAt7(2, gd3.x3, gd3.y3, gd3.z3, tmpCsgSelectionData, csgSelectionIndex);
                        pointAt7(3, gd3.x1, gd3.y1, gd3.z1, tmpCsgSelectionData, csgSelectionIndex);
                        pointAt7(4, gd3.x3, gd3.y3, gd3.z3, tmpCsgSelectionData, csgSelectionIndex);
                        pointAt7(5, gd3.x2, gd3.y2, gd3.z2, tmpCsgSelectionData, csgSelectionIndex);
                        colourise7(0, 6, Colour.vertexSelectedTmpColourR, Colour.vertexSelectedTmpColourG, Colour.vertexSelectedTmpColourB, 7f, tmpCsgSelectionData, csgSelectionIndex);
                        csgSelectionIndex += 6;
                    }
                } finally {
                    GDataCSG.selectionLock.unlock();
                }

                if (calculateCSG.compareAndSet(true, false)) {
                    boolean modified2 = true;
                    if (!c3d.getManipulator().isModified()) {
                        modified2 = false;
                        for (GDataCSG csg : csgData) {
                            if (!oldCsgData.contains(csg)) {
                                modified2 = true;
                                oldCsgData.clear();
                                oldCsgData.addAll(csgData);
                            }
                        }
                    }
                    final boolean modified = modified2;
                    final List<GDataCSG> csgData2 = csgData;
                    CompletableFuture.runAsync( () -> {
                        // Do asynchronous CSG calculations here...
                        int csgDataSize = 0;
                        int csgSolidVertexCount = 0;
                        int csgTransVertexCount = 0;

                        GDataCSG.staticLock.lock();
                        try {
                            if (modified) GDataCSG.resetCSG(df, true);
                            // GDataCSG.forceRecompile(df); // <- Check twice if this is really necessary!
                            if (modified != modifiedCSG) {
                                // Recompile on status change from "modified" to "unchanged"
                                GDataCSG.resetCSG(df, modified);
                                GDataCSG.forceRecompile(df);
                                for (GDataCSG csg : csgData2) {
                                    csg.drawAndParse(c3d, df, false);
                                    csg.cacheResult(df);
                                }
                            }

                            modifiedCSG = modified;
                            for (GDataCSG csg : csgData2) {
                                if (modified) csg.drawAndParse(c3d, df, false);
                                csg.cacheResult(df);
                                final int[] size = csg.getDataSize();
                                csgDataSize += size[0];
                                csgSolidVertexCount += size[1];
                                csgTransVertexCount += size[2];
                            }
                            GDataCSG.selectionLock.lock();
                            try {
                                GDataCSG.rebuildSelection(df);
                            } finally {
                                GDataCSG.selectionLock.unlock();
                            }

                            int csgIndex = 0;
                            int transparentCSGindex = csgSolidVertexCount;
                            float[] tmpCsgData = new float[csgDataSize];
                            // Fill array here!
                            final Vector4f[] v = new Vector4f[]{
                                    new Vector4f(0f, 0f, 0f, 1f),
                                    new Vector4f(0f, 0f, 0f, 1f),
                                    new Vector4f(0f, 0f, 0f, 1f),
                                    new Vector4f(0f, 0f, 0f, 1f)
                            };

                            for (GDataCSG csg : csgData2) {
                                for (GData3 gd3 : csg.getSurfaces()) {
                                    final boolean transparent = gd3.a < 1f;
                                    int tempIndex = csgIndex;
                                    if (transparent) {
                                        tempIndex = transparentCSGindex;
                                    }
                                    if (csg.parent == View.DUMMY_REFERENCE) {
                                        final float xn = gd3.xn;
                                        final float yn = gd3.yn;
                                        final float zn = gd3.zn;
                                        pointAt(0, gd3.x1, gd3.y1, gd3.z1, tmpCsgData, tempIndex);
                                        pointAt(1, gd3.x2, gd3.y2, gd3.z2, tmpCsgData, tempIndex);
                                        pointAt(2, gd3.x3, gd3.y3, gd3.z3, tmpCsgData, tempIndex);
                                        pointAt(3, gd3.x1, gd3.y1, gd3.z1, tmpCsgData, tempIndex);
                                        pointAt(4, gd3.x3, gd3.y3, gd3.z3, tmpCsgData, tempIndex);
                                        pointAt(5, gd3.x2, gd3.y2, gd3.z2, tmpCsgData, tempIndex);
                                        normal(0, 3, -xn, -yn, -zn, tmpCsgData, tempIndex);
                                        normal(3, 3, xn, yn, zn, tmpCsgData, tempIndex);
                                    } else {
                                        final Matrix4f m = csg.parent.productMatrix;

                                        v[0].x = gd3.x1;
                                        v[0].y = gd3.y1;
                                        v[0].z = gd3.z1;
                                        v[0].w = 1f;
                                        v[1].x = gd3.x2;
                                        v[1].y = gd3.y2;
                                        v[1].z = gd3.z2;
                                        v[1].w = 1f;
                                        v[2].x = gd3.x3;
                                        v[2].y = gd3.y3;
                                        v[2].z = gd3.z3;
                                        v[2].w = 1f;
                                        v[3].x = gd3.xn;
                                        v[3].y = gd3.yn;
                                        v[3].z = gd3.zn;
                                        v[3].w = 1f;
                                        Matrix4f.transform(m, v[0], v[0]);
                                        Matrix4f.transform(m, v[1], v[1]);
                                        Matrix4f.transform(m, v[2], v[2]);
                                        Matrix4f.transform(m, v[3], v[3]);
                                        // No normalization necessary (the shader does the job)!
                                        final float xn = v[3].x;
                                        final float yn = v[3].y;
                                        final float zn = v[3].z;
                                        pointAt(0, v[0].x, v[0].y, v[0].z, tmpCsgData, tempIndex);
                                        pointAt(1, v[1].x, v[1].y, v[1].z, tmpCsgData, tempIndex);
                                        pointAt(2, v[2].x, v[2].y, v[2].z, tmpCsgData, tempIndex);
                                        pointAt(3, v[0].x, v[0].y, v[0].z, tmpCsgData, tempIndex);
                                        pointAt(4, v[2].x, v[2].y, v[2].z, tmpCsgData, tempIndex);
                                        pointAt(5, v[1].x, v[1].y, v[1].z, tmpCsgData, tempIndex);
                                        if (m.determinant() < 0f) {
                                            normal(0, 3, xn, yn, zn, tmpCsgData, tempIndex);
                                            normal(3, 3, -xn, -yn, -zn, tmpCsgData, tempIndex);
                                        } else {
                                            normal(0, 3, -xn, -yn, -zn, tmpCsgData, tempIndex);
                                            normal(3, 3, xn, yn, zn, tmpCsgData, tempIndex);
                                        }
                                    }
                                    colourise(0, 6, gd3.r, gd3.g, gd3.b, gd3.a, tmpCsgData, tempIndex);
                                    if (transparent) {
                                        transparentCSGindex += 6;
                                    } else {
                                        csgIndex += 6;
                                    }
                                }
                            }

                            lock.lock();
                            dataCSG = tmpCsgData;
                            solidCSGsize= csgIndex;
                            transparentCSGoffset = csgIndex;
                            transparentCSGsize = csgTransVertexCount;
                            lock.unlock();
                        } catch (Exception ex) {
                            NLogger.error(getClass(), ex);
                        } finally {
                            GDataCSG.staticLock.unlock();
                            calculateCSG.set(true);
                        }
                    });
                }

                final boolean smoothVertices = OpenGLRenderer.getSmoothing().get();
                if (smoothVertices) {
                    tmpSelectedVertices = new TreeSet<>();
                    for (Vertex vertex : vertices) {
                        if (selectedVertices.contains(vertex)) {
                            tmpSelectedVertices.add(vertex);
                        }
                    }
                }
                final Object[] smoothObj = smoothVertices ? vm.getSmoothedVertices(tmpSelectedVertices) : null;
                final int lineMode = c3d.getLineMode();
                final boolean meshLines = c3d.isMeshLines();
                final boolean subfileMeshLines = c3d.isSubMeshLines();
                final boolean condlineMode = renderMode == 6;
                final boolean hideCondlines = !condlineMode && lineMode > 1;
                final boolean hideLines = !condlineMode && lineMode > 2;
                final float zoom = c3d.getZoomLevel();
                final Matrix4f viewport = c3d.getViewport();
                final Manipulator manipulator = c3d.getManipulator();
                final Matrix4f transform = manipulator.getTempTransformation4f();
                final boolean isTransforming = manipulator.isModified();
                final boolean moveAdjacentData = MiscToggleToolItem.isMovingAdjacentData();
                final boolean hiQualityEdges = LineThicknessToolItem.hasHiQualityEdges() && !isTransforming;

                final List<Matrix4f> stud1Matrices;
                final List<Matrix4f> stud2Matrices;

                if (drawStudLogo) {
                    stud1Matrices = new ArrayList<>();
                    stud2Matrices = new ArrayList<>();
                } else {
                    stud1Matrices = null;
                    stud2Matrices = null;
                }

                int localTriangleSize = 0;
                int localLineSize = 0;
                int localCondlineSize = 0;
                int localTempLineSize = 0;
                @SuppressWarnings("unchecked")
                int localVerticesSize = vertices.size() + (smoothVertices ? ((List<Vertex>) smoothObj[0]).size() : 0);
                final int localSelectedVerticesSize;
                int localSelectionLineSize = 0;

                int triangleVertexCount = 0;
                int transparentTriangleVertexCount = 0;
                int lineVertexCount = 0;
                int condlineVertexCount = 0;
                int tempLineVertexCount = 0;
                int selectionLineVertexCount = 0;

                if (smoothVertices) {
                    @SuppressWarnings("unchecked")
                    SortedMap<Integer, List<Integer>> tmpAdjacency = (TreeMap<Integer, List<Integer>>) smoothObj[2];
                    @SuppressWarnings("unchecked")
                    SortedMap<Vertex, Integer> tmpIndex = (TreeMap<Vertex, Integer>) smoothObj[1];
                    smoothVertexAdjacency = tmpAdjacency;
                    smoothVertexIndmap = tmpIndex;
                    for (List<Integer> lst : smoothVertexAdjacency.values()) {
                        final int size = lst.size();
                        localSelectionLineSize += 14 * size;
                        selectionLineVertexCount += 2 * size;
                    }
                }

                // Pre-compute vertex transformations for Move Adjacent Data
                SortedMap<Vertex, Vector4f> transformedVerts = null;
                List<Vertex> transformedVertices = null;
                if (isTransforming && moveAdjacentData) {
                    transformedVerts = new TreeMap<>();
                    transformedVertices = new ArrayList<>();
                    for (Vertex v : vertices) {
                        if (selectedVertices.contains(v) && !transformedVerts.containsKey(v)) {
                            Vector4f tv = Matrix4f.transform(transform, v.toVector4f(), new Vector4f());
                            transformedVerts.put(v, tv);
                            transformedVertices.add(new Vertex(tv.x, tv.y, tv.z, true));
                        }
                    }
                    for (GDataAndWinding gw : dataInOrder) {
                        final GData gd = gw.data;
                        if (selectedData.contains(gd)) {
                            Vertex[] verts = vertexMap.get(gd);
                            if (verts != null) {
                                for (Vertex v : verts) {
                                    if (!transformedVerts.containsKey(v)) {
                                        Vector4f tv = Matrix4f.transform(transform, v.toVector4f(), new Vector4f());
                                        transformedVerts.put(v, tv);
                                        transformedVertices.add(new Vertex(tv.x, tv.y, tv.z, true));
                                    }
                                }
                            }
                        }
                    }
                    localVerticesSize += transformedVertices.size();
                }

                final boolean showingCondlineControlPoints = condlineMode || c3d.isShowingCondlineControlPoints();

                // Only do "heavy" CPU condline computing with the special condline mode
                // (if the condline was not shown before)
                if (condlineMode) {
                    dataInOrder.parallelStream().forEach((GDataAndWinding gw) -> {
                        GData gd = gw.data;
                        if (gd.type() == 5) {
                            ((GData5) gd).isShown(viewport, cacheViewByProjection, zoom);
                        }
                    });
                }

                // Calculate the buffer sizes
                // Lines are never transparent!
                for (GDataAndWinding gw : dataInOrder) {

                    final GData gd = gw.data;
                    final boolean selected = selectedData.contains(gd);
                    final int type = gd.type();

                    dataToRemove.remove(gd);

                    // If anything is transformed, transform it here
                    // and update the vertex positions (vertexMap) and normals for it (normalMap)
                    if (isTransforming && type > 1) {
                        if (moveAdjacentData) {
                            if (selected || ltv.containsKey(gd)) {
                                boolean needNormal = false;
                                Vertex[] verts = vertexMap.get(gd);
                                Vertex[] nverts = new Vertex[verts.length];
                                for (int i = 0; i < verts.length; i++) {
                                    Vector4f v = transformedVerts.getOrDefault(verts[i], verts[i].toVector4fm());
                                    needNormal = needNormal || verts[i].toVector4fm() != v;
                                    nverts[i] = new Vertex(v.x, v.y, v.z, true);
                                }
                                vertexMap.put(gd, nverts);
                                if (needNormal) {
                                    switch (type) {
                                    case 3:
                                    {
                                        float xn = (nverts[2].y - nverts[0].y) * (nverts[1].z - nverts[0].z) - (nverts[2].z - nverts[0].z) * (nverts[1].y - nverts[0].y);
                                        float yn = (nverts[2].z - nverts[0].z) * (nverts[1].x - nverts[0].x) - (nverts[2].x - nverts[0].x) * (nverts[1].z - nverts[0].z);
                                        float zn = (nverts[2].x - nverts[0].x) * (nverts[1].y - nverts[0].y) - (nverts[2].y - nverts[0].y) * (nverts[1].x - nverts[0].x);
                                        normalMap.put(gd, new float[]{
                                                xn, yn, zn,
                                                xn, yn, zn,
                                                xn, yn, zn});
                                    }
                                    break;
                                    case 4:
                                    {
                                        final Vector3f[] normals = new Vector3f[] { new Vector3f(), new Vector3f(), new Vector3f(), new Vector3f() };
                                        {
                                            final Vector3f[] lineVectors = new Vector3f[] { new Vector3f(), new Vector3f(), new Vector3f(), new Vector3f() };
                                            Vector3f.sub(new Vector3f(nverts[1].x, nverts[1].y, nverts[1].z), new Vector3f(nverts[0].x, nverts[0].y, nverts[0].z), lineVectors[0]);
                                            Vector3f.sub(new Vector3f(nverts[2].x, nverts[2].y, nverts[2].z), new Vector3f(nverts[1].x, nverts[1].y, nverts[1].z), lineVectors[1]);
                                            Vector3f.sub(new Vector3f(nverts[3].x, nverts[3].y, nverts[3].z), new Vector3f(nverts[2].x, nverts[2].y, nverts[2].z), lineVectors[2]);
                                            Vector3f.sub(new Vector3f(nverts[0].x, nverts[0].y, nverts[0].z), new Vector3f(nverts[3].x, nverts[3].y, nverts[3].z), lineVectors[3]);
                                            Vector3f.cross(lineVectors[0], lineVectors[1], normals[0]);
                                            Vector3f.cross(lineVectors[1], lineVectors[2], normals[1]);
                                            Vector3f.cross(lineVectors[2], lineVectors[3], normals[2]);
                                            Vector3f.cross(lineVectors[3], lineVectors[0], normals[3]);
                                        }
                                        Vector3f quadNormal = new Vector3f();
                                        for (int i = 0; i < 4; i++) {
                                            Vector3f.add(normals[i], quadNormal, quadNormal);
                                        }
                                        quadNormal.negate();
                                        normalMap.put(gd, new float[]{
                                                quadNormal.x, quadNormal.y, quadNormal.z,
                                                quadNormal.x, quadNormal.y, quadNormal.z,
                                                quadNormal.x, quadNormal.y, quadNormal.z,
                                                quadNormal.x, quadNormal.y, quadNormal.z});
                                    }
                                    break;
                                    default:
                                        break;
                                    }
                                }
                            }
                        } else if (selected) {
                            Vertex[] verts = vertexMap.get(gd);
                            Vertex[] nverts = new Vertex[verts.length];
                            for (int i = 0; i < verts.length; i++) {
                                Vector4f v = Matrix4f.transform(transform, verts[i].toVector4f(), new Vector4f());
                                nverts[i] = new Vertex(v.x, v.y, v.z, true);
                            }
                            vertexMap.put(gd, nverts);
                            switch (type) {
                            case 3:
                            {
                                float xn = (nverts[2].y - nverts[0].y) * (nverts[1].z - nverts[0].z) - (nverts[2].z - nverts[0].z) * (nverts[1].y - nverts[0].y);
                                float yn = (nverts[2].z - nverts[0].z) * (nverts[1].x - nverts[0].x) - (nverts[2].x - nverts[0].x) * (nverts[1].z - nverts[0].z);
                                float zn = (nverts[2].x - nverts[0].x) * (nverts[1].y - nverts[0].y) - (nverts[2].y - nverts[0].y) * (nverts[1].x - nverts[0].x);
                                normalMap.put(gd, new float[]{
                                        xn, yn, zn,
                                        xn, yn, zn,
                                        xn, yn, zn});
                            }
                            break;
                            case 4:
                            {
                                final Vector3f[] normals = new Vector3f[] { new Vector3f(), new Vector3f(), new Vector3f(), new Vector3f() };
                                {
                                    final Vector3f[] lineVectors = new Vector3f[] { new Vector3f(), new Vector3f(), new Vector3f(), new Vector3f() };
                                    Vector3f.sub(new Vector3f(nverts[1].x, nverts[1].y, nverts[1].z), new Vector3f(nverts[0].x, nverts[0].y, nverts[0].z), lineVectors[0]);
                                    Vector3f.sub(new Vector3f(nverts[2].x, nverts[2].y, nverts[2].z), new Vector3f(nverts[1].x, nverts[1].y, nverts[1].z), lineVectors[1]);
                                    Vector3f.sub(new Vector3f(nverts[3].x, nverts[3].y, nverts[3].z), new Vector3f(nverts[2].x, nverts[2].y, nverts[2].z), lineVectors[2]);
                                    Vector3f.sub(new Vector3f(nverts[0].x, nverts[0].y, nverts[0].z), new Vector3f(nverts[3].x, nverts[3].y, nverts[3].z), lineVectors[3]);
                                    Vector3f.cross(lineVectors[0], lineVectors[1], normals[0]);
                                    Vector3f.cross(lineVectors[1], lineVectors[2], normals[1]);
                                    Vector3f.cross(lineVectors[2], lineVectors[3], normals[2]);
                                    Vector3f.cross(lineVectors[3], lineVectors[0], normals[3]);
                                }
                                Vector3f quadNormal = new Vector3f();
                                for (int i = 0; i < 4; i++) {
                                    Vector3f.add(normals[i], quadNormal, quadNormal);
                                }
                                quadNormal.negate();
                                normalMap.put(gd, new float[]{
                                        quadNormal.x, quadNormal.y, quadNormal.z,
                                        quadNormal.x, quadNormal.y, quadNormal.z,
                                        quadNormal.x, quadNormal.y, quadNormal.z,
                                        quadNormal.x, quadNormal.y, quadNormal.z});
                            }
                            break;
                            default:
                                break;
                            }
                        }
                    }

                    // Calculate the buffer size for selected objects
                    if (selected) {
                        selectionSet.add(gd);

                        switch (type) {
                        case 2:
                            localSelectionLineSize += 14;
                            selectionLineVertexCount += 2;
                            break;
                        case 3, 5:
                            localSelectionLineSize += 42;
                            selectionLineVertexCount += 6;
                            break;
                        case 4:
                            localSelectionLineSize += 56;
                            selectionLineVertexCount += 8;
                            break;
                        default:
                            break;
                        }
                    }


                    if (!gd.visible) {
                        hiddenSet.add(gd);
                        continue;
                    }

                    switch (type) {
                    case 1:
                        // Collect stud matrices here...
                        if (drawStudLogo) {
                            GData1 gd1 = (GData1) gd;
                            // Well, it is better to use one VAO for each logo and
                            // iterate with different matrices over the VAO!
                            if (filesWithLogo1.contains(gd1.shortName)) {
                                stud1Matrices.add(gd1.productMatrix);
                            } else if (filesWithLogo2.contains(gd1.shortName)) {
                                stud2Matrices.add(gd1.productMatrix);
                            }
                        }
                        continue;
                    case 2:
                        if (hideLines) {
                            continue;
                        }
                        final GData2 gd2 = (GData2) gd;
                        if (gd2.isLine) {
                            if (hiQualityEdges) continue;
                            localLineSize += 14;
                            lineVertexCount += 2;
                        } else {
                            localLineSize += 28;
                            lineVertexCount += 4;
                        }
                        continue;
                    case 3:
                        final GData3 gd3 = (GData3) gd;
                        if (gd3.isTriangle) {
                            if (drawWireframe || meshLines && (subfileMeshLines || mainFileContent.contains(gw.data))) {
                                localTempLineSize += 42;
                                tempLineVertexCount += 6;
                            }
                            switch (renderMode) {
                            case -1:
                                continue;
                            case 0, 1, 2, 3, 6, 7, 8, 9:
                                localTriangleSize += 60;
                                if (gd3.a < 1f) {
                                    transparentTriangleVertexCount += 6;
                                } else {
                                    triangleVertexCount += 6;
                                }
                                continue;
                            case 4:
                                if (gw.noclip) {
                                    localTriangleSize += 60;
                                    if (gd3.a < 1f) {
                                        transparentTriangleVertexCount += 6;
                                    } else {
                                        triangleVertexCount += 6;
                                    }
                                } else {
                                    localTriangleSize += 30;
                                    if (gd3.a < 1f) {
                                        transparentTriangleVertexCount += 3;
                                    } else {
                                        triangleVertexCount += 3;
                                    }
                                }
                                continue;
                            default:
                                continue;
                            }
                        } else {
                            localLineSize += 168;
                            lineVertexCount += 24;
                        }
                        continue;
                    case 4:
                        final GData4 gd4 = (GData4) gd;
                        if (drawWireframe || meshLines && (subfileMeshLines || mainFileContent.contains(gw.data))) {
                            localTempLineSize += 56;
                            tempLineVertexCount += 8;
                        }
                        switch (renderMode) {
                        case -1:
                            continue;
                        case 0, 1, 2, 3, 6, 7, 8, 9:
                            localTriangleSize += 120;
                            if (gd4.a < 1f) {
                                transparentTriangleVertexCount += 12;
                            } else {
                                triangleVertexCount += 12;
                            }
                            continue;
                        case 4:
                            if (gw.noclip) {
                                localTriangleSize += 120;
                                if (gd4.a < 1f) {
                                    transparentTriangleVertexCount += 12;
                                } else {
                                    triangleVertexCount += 12;
                                }
                            } else {
                                localTriangleSize += 60;
                                if (gd4.a < 1f) {
                                    transparentTriangleVertexCount += 6;
                                } else {
                                    triangleVertexCount += 6;
                                }
                            }
                            continue;
                        default:
                            continue;
                        }
                    case 5:
                        if (hideCondlines || hiQualityEdges) {
                            continue;
                        }
                        // Condlines are tricky, since I have to calculate their visibility
                        localCondlineSize += 30;
                        condlineVertexCount += 2;
                        continue;
                    default:
                        continue;
                    }
                }

                // for GL_TRIANGLES
                float[] triangleData = new float[localTriangleSize];
                // for GL_LINES
                float[] lineData = new float[localLineSize];
                float[] condlineData = new float[localCondlineSize];
                float[] tempLineData = new float[localTempLineSize];
                float[] selectionLineData = new float[localSelectionLineSize];

                // for GL_POINTS
                float[] vertexData = new float[localVerticesSize * 7];

                // Build the vertex array
                {
                    final float r = Colour.vertexColourR;
                    final float g = Colour.vertexColourG;
                    final float b = Colour.vertexColourB;
                    final float r2 = Colour.vertexSelectedTmpColourR;
                    final float g2 = Colour.vertexSelectedTmpColourG;
                    final float b2 = Colour.vertexSelectedTmpColourB;
                    int i = 0;

                    if (smoothVertices) {
                        localSelectedVerticesSize = 0;
                        for(Vertex v : vertices) {
                            vertexData[i] = v.x;
                            vertexData[i + 1] = v.y;
                            vertexData[i + 2] = v.z;
                            vertexData[i + 3] = r;
                            vertexData[i + 4] = g;
                            vertexData[i + 5] = b;
                            if (showingCondlineControlPoints) {
                                vertexData[i + 6] = hiddenVertices.contains(v) ? 0f : 7f;
                            } else {
                                vertexData[i + 6] = hiddenVertices.contains(v) || pureCondlineControlPoints.contains(v) ? 0f : 7f;
                            }
                            i += 7;
                        }

                        @SuppressWarnings("unchecked")
                        List<Vertex> verts = (List<Vertex>) smoothObj[0];
                        for(Vertex v : verts) {
                            vertexData[i] = v.x;
                            vertexData[i + 1] = v.y;
                            vertexData[i + 2] = v.z;
                            vertexData[i + 3] = r2;
                            vertexData[i + 4] = g2;
                            vertexData[i + 5] = b2;
                            vertexData[i + 6] = 7f;
                            i += 7;
                        }
                    } else {
                        localSelectedVerticesSize = selectedVertices.size();
                        if (!selectedVertices.isEmpty()) {
                            for(Vertex v : vertices) {
                                if (selectedVertices.contains(v)) {
                                    vertexData[i] = v.x;
                                    vertexData[i + 1] = v.y;
                                    vertexData[i + 2] = v.z;
                                    vertexData[i + 3] = r2;
                                    vertexData[i + 4] = g2;
                                    vertexData[i + 5] = b2;
                                    vertexData[i + 6] = 7f;
                                    i += 7;
                                }
                            }
                        }

                        for(Vertex v : vertices) {
                            if (!selectedVertices.contains(v)) {
                                vertexData[i] = v.x;
                                vertexData[i + 1] = v.y;
                                vertexData[i + 2] = v.z;
                                vertexData[i + 3] = r;
                                vertexData[i + 4] = g;
                                vertexData[i + 5] = b;
                                if (showingCondlineControlPoints) {
                                    vertexData[i + 6] = hiddenVertices.contains(v) ? 0f : 7f;
                                } else {
                                    vertexData[i + 6] = hiddenVertices.contains(v) || pureCondlineControlPoints.contains(v) ? 0f : 7f;
                                }

                                i += 7;
                            }
                        }
                    }

                    if (isTransforming && moveAdjacentData) {
                        for(Vertex v : transformedVertices) {
                            vertexData[i] = v.x;
                            vertexData[i + 1] = v.y;
                            vertexData[i + 2] = v.z;
                            vertexData[i + 3] = r2;
                            vertexData[i + 4] = g2;
                            vertexData[i + 5] = b2;
                            vertexData[i + 6] = 7f;
                            i += 7;
                        }
                    }
                }


                Vertex[] v;
                int triangleIndex = 0;
                int transparentTriangleIndex = triangleVertexCount;
                int lineIndex = 0;
                int condlineIndex = 0;
                int tempLineIndex = 0;
                int selectionLineIndex = 0;

                if (smoothVertices) {
                    @SuppressWarnings("unchecked")
                    List<Vertex> verts = (List<Vertex>) smoothObj[0];
                    for (Vertex v1 : verts) {
                        if (smoothVertexAdjacency.containsKey(smoothVertexIndmap.get(v1))) {
                            for (Integer i : smoothVertexAdjacency.get(smoothVertexIndmap.get(v1))) {
                                Vertex v2 = verts.get(i);
                                pointAt7(0, v1.x, v1.y, v1.z, selectionLineData, selectionLineIndex);
                                pointAt7(1, v2.x, v2.y, v2.z, selectionLineData, selectionLineIndex);
                                colourise7(0, 2, Colour.vertexSelectedTmpColourR, Colour.vertexSelectedTmpColourG, Colour.vertexSelectedTmpColourB, 7f, selectionLineData, selectionLineIndex);
                                selectionLineIndex += 2;
                            }
                        }
                    }
                }

                float xn = 0f;
                float yn = 0f;
                float zn = 0f;
                float xn1 = 0f;
                float yn1 = 0f;
                float zn1 = 0f;
                float xn2 = 0f;
                float yn2 = 0f;
                float zn2 = 0f;
                float xn3 = 0f;
                float yn3 = 0f;
                float zn3 = 0f;
                float xn4 = 0f;
                float yn4 = 0f;
                float zn4 = 0f;

                // [0] hi-quality solid lines
                // [1] hi-quality transparent lines
                // [2] hi-quality solid condlines
                // [3] hi-quality transparent condlines
                float[][] hiQualityEdgeData = null;
                int[][] hiQualityEdgeIndices = null;
                if (hiQualityEdges) {
                    hiQualityEdgeData = new float[4][];
                    hiQualityEdgeIndices = new int[4][];
                    EdgeData[] edgeData = HiQualityEdgeCalculator.hiQualityEdgeData(dataInOrder,
                            dataLinesList, indicesLines, dataTransparentLines, indicesTransparentLines,
                            dataCondlinesList, indicesCondlines, dataTransparentCondlines, indicesTransparentCondlines,
                            hiddenSet, hideLines, hideCondlines, condlineMode, renderMode == 1, renderMode == 9);
                    hiQualityEdgeData[0] = edgeData[0].vertices();
                    hiQualityEdgeData[1] = edgeData[1].vertices();
                    hiQualityEdgeData[2] = edgeData[2].vertices();
                    hiQualityEdgeData[3] = edgeData[3].vertices();
                    hiQualityEdgeIndices[0] = edgeData[0].indices();
                    hiQualityEdgeIndices[1] = edgeData[1].indices();
                    hiQualityEdgeIndices[2] = edgeData[2].indices();
                    hiQualityEdgeIndices[3] = edgeData[3].indices();
                }

                // Iterate the objects and generate the buffer data
                // TEXMAP and Real Backface Culling are quite "the same", but they need different vertex normals / materials
                for (GDataAndWinding gw : dataInOrder) {
                    final GData gd = gw.data;

                    final int type = gd.type();
                    final boolean selected = selectionSet.contains(gd);

                    if (selected) {
                        v = vertexMap.get(gd);
                        switch (type) {
                        case 2:
                            pointAt7(0, v[0].x, v[0].y, v[0].z, selectionLineData, selectionLineIndex);
                            pointAt7(1, v[1].x, v[1].y, v[1].z, selectionLineData, selectionLineIndex);
                            colourise7(0, 2, Colour.vertexSelectedTmpColourR, Colour.vertexSelectedTmpColourG, Colour.vertexSelectedTmpColourB, 7f, selectionLineData, selectionLineIndex);
                            selectionLineIndex += 2;
                            break;
                        case 3:
                            pointAt7(0, v[0].x, v[0].y, v[0].z, selectionLineData, selectionLineIndex);
                            pointAt7(1, v[1].x, v[1].y, v[1].z, selectionLineData, selectionLineIndex);
                            pointAt7(2, v[1].x, v[1].y, v[1].z, selectionLineData, selectionLineIndex);
                            pointAt7(3, v[2].x, v[2].y, v[2].z, selectionLineData, selectionLineIndex);
                            pointAt7(4, v[2].x, v[2].y, v[2].z, selectionLineData, selectionLineIndex);
                            pointAt7(5, v[0].x, v[0].y, v[0].z, selectionLineData, selectionLineIndex);
                            if (((GData3) gd).isTriangle) {
                                colourise7(0, 6, Colour.vertexSelectedTmpColourR, Colour.vertexSelectedTmpColourG, Colour.vertexSelectedTmpColourB, 7f, selectionLineData, selectionLineIndex);
                            } else {
                                colourise7(0, 4, Colour.vertexSelectedTmpColourR, Colour.vertexSelectedTmpColourG, Colour.vertexSelectedTmpColourB, 7f, selectionLineData, selectionLineIndex);
                            }
                            selectionLineIndex += 6;
                            break;
                        case 4:
                            pointAt7(0, v[0].x, v[0].y, v[0].z, selectionLineData, selectionLineIndex);
                            pointAt7(1, v[1].x, v[1].y, v[1].z, selectionLineData, selectionLineIndex);
                            pointAt7(2, v[1].x, v[1].y, v[1].z, selectionLineData, selectionLineIndex);
                            pointAt7(3, v[2].x, v[2].y, v[2].z, selectionLineData, selectionLineIndex);
                            pointAt7(4, v[2].x, v[2].y, v[2].z, selectionLineData, selectionLineIndex);
                            pointAt7(5, v[3].x, v[3].y, v[3].z, selectionLineData, selectionLineIndex);
                            pointAt7(6, v[3].x, v[3].y, v[3].z, selectionLineData, selectionLineIndex);
                            pointAt7(7, v[0].x, v[0].y, v[0].z, selectionLineData, selectionLineIndex);
                            colourise7(0, 8, Colour.vertexSelectedTmpColourR, Colour.vertexSelectedTmpColourG, Colour.vertexSelectedTmpColourB, 7f, selectionLineData, selectionLineIndex);
                            selectionLineIndex += 8;
                            break;
                        case 5:
                            pointAt7(0, v[0].x, v[0].y, v[0].z, selectionLineData, selectionLineIndex);
                            pointAt7(1, v[1].x, v[1].y, v[1].z, selectionLineData, selectionLineIndex);
                            pointAt7(2, v[0].x, v[0].y, v[0].z, selectionLineData, selectionLineIndex);
                            pointAt7(3, v[2].x, v[2].y, v[2].z, selectionLineData, selectionLineIndex);
                            pointAt7(4, v[0].x, v[0].y, v[0].z, selectionLineData, selectionLineIndex);
                            pointAt7(5, v[3].x, v[3].y, v[3].z, selectionLineData, selectionLineIndex);
                            colourise7(0, 2, Colour.vertexSelectedTmpColourR, Colour.vertexSelectedTmpColourG, Colour.vertexSelectedTmpColourB, 7f, selectionLineData, selectionLineIndex);
                            colourise7(2, 2, Colour.condlineSelectedColourR, Colour.condlineSelectedColourG, Colour.condlineSelectedColourB, 7f, selectionLineData, selectionLineIndex);
                            colourise7(4, 2, Colour.condlineSelectedColourR / 2f, Colour.condlineSelectedColourG / 2f, Colour.condlineSelectedColourB / 2f, 7f, selectionLineData, selectionLineIndex);
                            selectionLineIndex += 6;
                            break;
                        default:
                            break;
                        }
                    }

                    if (hiddenSet.contains(gd)) {
                        continue;
                    }
                    switch (type) {
                    case 2:
                        if (hideLines) {
                            continue;
                        }
                        GData2 gd2 = (GData2) gd;
                        v = vertexMap.get(gd);
                        if (gd2.isLine) {
                            if (hiQualityEdges) continue;
                            pointAt7(0, v[0].x, v[0].y, v[0].z, lineData, lineIndex);
                            pointAt7(1, v[1].x, v[1].y, v[1].z, lineData, lineIndex);
                            if (renderMode != 1 && renderMode != 9) {
                                colourise7(0, 2, gd2.r, gd2.g, gd2.b, 7f, lineData, lineIndex);
                            } else if (renderMode == 1) {
                                final float r = MathHelper.randomFloat(gd2.id, 0);
                                final float g = MathHelper.randomFloat(gd2.id, 1);
                                final float b = MathHelper.randomFloat(gd2.id, 2);
                                colourise7(0, 2, r, g, b, 7f, lineData, lineIndex);
                            } else if (renderMode == 9) {
                                final int id = gd2.parent == View.DUMMY_REFERENCE ? gd2.id : gd2.parent.firstRef.id;
                                final float r = MathHelper.randomFloat(id, 0);
                                final float g = MathHelper.randomFloat(id, 1);
                                final float b = MathHelper.randomFloat(id, 2);
                                colourise7(0, 2, r, g, b, 7f, lineData, lineIndex);
                            }
                            lineIndex += 2;
                        } else {
                            lineIndex += gd2.insertDistanceMeter(v, lineData, lineIndex);
                        }
                        continue;
                    case 3:
                        GData3 gd3 = (GData3) gd;
                        v = vertexMap.get(gd);
                        if (gd3.isTriangle) {
                            final boolean transparent = gd3.a < 1f;
                            int tempIndex = triangleIndex;
                            if (transparent) {
                                tempIndex = transparentTriangleIndex;
                            }

                            if (smoothShading) {
                                if ((normal = normalMap.get(gd)) != null) {
                                    xn1 = normal[0];
                                    yn1 = normal[1];
                                    zn1 = normal[2];
                                    xn2 = xn1; yn2 = yn1; zn2 = zn1;
                                    xn3 = xn1; yn3 = yn1; zn3 = zn1;
                                } else {
                                    final Vector3f[] normals = vertexNormals.get(gd);
                                    {
                                        final Vector3f n = normals[0];
                                        xn1 = n.x;
                                        yn1 = n.y;
                                        zn1 = n.z;
                                    }
                                    {
                                        final Vector3f n = normals[1];
                                        xn2 = n.x;
                                        yn2 = n.y;
                                        zn2 = n.z;
                                    }
                                    {
                                        final Vector3f n = normals[2];
                                        xn3 = n.x;
                                        yn3 = n.y;
                                        zn3 = n.z;
                                    }
                                }
                            } else {
                                if ((normal = normalMap.get(gd)) != null) {
                                    xn = normal[0];
                                    yn = normal[1];
                                    zn = normal[2];
                                } else {
                                    nv.x = gd3.xn;
                                    nv.y = gd3.yn;
                                    nv.z = gd3.zn;
                                    nv.w = 1f;
                                    Matrix4f loc = matrixMap.get(gd3.parent);
                                    Matrix4f.transform(loc, nv, nv);
                                    xn = nv.x;
                                    yn = nv.y;
                                    zn = nv.z;
                                }
                            }

                            if (drawWireframe || meshLines && (subfileMeshLines || mainFileContent.contains(gw.data))) {
                                pointAt7(0, v[0].x, v[0].y, v[0].z, tempLineData, tempLineIndex);
                                pointAt7(1, v[1].x, v[1].y, v[1].z, tempLineData, tempLineIndex);
                                pointAt7(2, v[1].x, v[1].y, v[1].z, tempLineData, tempLineIndex);
                                pointAt7(3, v[2].x, v[2].y, v[2].z, tempLineData, tempLineIndex);
                                pointAt7(4, v[2].x, v[2].y, v[2].z, tempLineData, tempLineIndex);
                                pointAt7(5, v[0].x, v[0].y, v[0].z, tempLineData, tempLineIndex);
                                colourise7(0, 6, Colour.meshlineColourR, Colour.meshlineColourG, Colour.meshlineColourB, 7f, tempLineData, tempLineIndex);
                                tempLineIndex += 6;
                            }
                            int tmpRenderMode = renderMode;
                            if (tmpRenderMode < 6  && tmpRenderMode > 1 && gw.noclip) {
                                tmpRenderMode = 0;
                            }
                            switch (tmpRenderMode) {
                            case -1:
                                continue;
                            case 0:
                            {
                                pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(3, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(4, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(5, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                colourise(0, 6, gd3.r, gd3.g, gd3.b, gd3.a, triangleData, tempIndex);
                                if (smoothShading) {
                                    normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                    normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                    normal(2, 1, xn3, yn3, zn3, triangleData, tempIndex);
                                    normal(3, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                                    normal(4, 1, -xn3, -yn3, -zn3, triangleData, tempIndex);
                                    normal(5, 1, -xn2, -yn2, -zn2, triangleData, tempIndex);
                                } else {
                                    if (gw.negativeDeterminant) {
                                        normal(0, 3, xn, yn, zn, triangleData, tempIndex);
                                        normal(3, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                    } else {
                                        normal(0, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                        normal(3, 3, xn, yn, zn, triangleData, tempIndex);
                                    }
                                }
                                if (transparent) {
                                    transparentTriangleIndex += 6;
                                } else {
                                    triangleIndex += 6;
                                }
                                continue;
                            }
                            case 1, 9:
                            {
                                final float r;
                                final float g;
                                final float b;
                                if (tmpRenderMode == 1) {
                                    r = MathHelper.randomFloat(gd3.id, 0);
                                    g = MathHelper.randomFloat(gd3.id, 1);
                                    b = MathHelper.randomFloat(gd3.id, 2);
                                } else {
                                    final int id = gd3.parent == View.DUMMY_REFERENCE ? gd3.id : gd3.parent.firstRef.id;
                                    r = MathHelper.randomFloat(id, 0);
                                    g = MathHelper.randomFloat(id, 1);
                                    b = MathHelper.randomFloat(id, 2);
                                }

                                pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(3, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(4, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(5, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                colourise(0, 6, r, g, b, gd3.a, triangleData, tempIndex);
                                if (smoothShading) {
                                    normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                    normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                    normal(2, 1, xn3, yn3, zn3, triangleData, tempIndex);
                                    normal(3, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                                    normal(4, 1, -xn3, -yn3, -zn3, triangleData, tempIndex);
                                    normal(5, 1, -xn2, -yn2, -zn2, triangleData, tempIndex);
                                } else {
                                    if (gw.negativeDeterminant) {
                                        normal(0, 3, xn, yn, zn, triangleData, tempIndex);
                                        normal(3, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                    } else {
                                        normal(0, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                        normal(3, 3, xn, yn, zn, triangleData, tempIndex);
                                    }
                                }
                                if (transparent) {
                                    transparentTriangleIndex += 6;
                                } else {
                                    triangleIndex += 6;
                                }
                                continue;
                            }
                            case 2, 6:
                            {
                                pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(3, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(4, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(5, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);


                                switch (gw.winding) {
                                case CW:
                                    if (gw.negativeDeterminant ^ gw.invertNext) {
                                        colourise(0, 3, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd3.a, triangleData, tempIndex);
                                        colourise(3, 3, Colour.bfcFrontColourR, Colour.bfcFrontColourG, Colour.bfcFrontColourB, gd3.a, triangleData, tempIndex);
                                    } else {
                                        colourise(3, 3, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd3.a, triangleData, tempIndex);
                                        colourise(0, 3, Colour.bfcFrontColourR, Colour.bfcFrontColourG, Colour.bfcFrontColourB, gd3.a, triangleData, tempIndex);
                                    }
                                    break;
                                case CCW:
                                    if (gw.negativeDeterminant ^ gw.invertNext) {
                                        colourise(3, 3, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd3.a, triangleData, tempIndex);
                                        colourise(0, 3, Colour.bfcFrontColourR, Colour.bfcFrontColourG, Colour.bfcFrontColourB, gd3.a, triangleData, tempIndex);
                                    } else {
                                        colourise(0, 3, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd3.a, triangleData, tempIndex);
                                        colourise(3, 3, Colour.bfcFrontColourR, Colour.bfcFrontColourG, Colour.bfcFrontColourB, gd3.a, triangleData, tempIndex);
                                    }
                                    break;
                                case NOCERTIFY:
                                    colourise(0, 6, Colour.bfcUncertifiedColourR, Colour.bfcUncertifiedColourG, Colour.bfcUncertifiedColourB, gd3.a, triangleData, tempIndex);
                                    break;
                                default:
                                    break;
                                }
                                if (smoothShading) {
                                    normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                    normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                    normal(2, 1, xn3, yn3, zn3, triangleData, tempIndex);
                                    normal(3, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                                    normal(4, 1, -xn3, -yn3, -zn3, triangleData, tempIndex);
                                    normal(5, 1, -xn2, -yn2, -zn2, triangleData, tempIndex);
                                } else {
                                    if (gw.negativeDeterminant) {
                                        normal(0, 3, xn, yn, zn, triangleData, tempIndex);
                                        normal(3, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                    } else {
                                        normal(0, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                        normal(3, 3, xn, yn, zn, triangleData, tempIndex);
                                    }
                                }
                                if (transparent) {
                                    transparentTriangleIndex += 6;
                                } else {
                                    triangleIndex += 6;
                                }
                                continue;
                            }
                            case 7, 8:
                            {
                                pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(3, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(4, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(5, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);

                                if (tmpRenderMode == 7) {
                                    colourise(0, 6, 0f, 0f, 1f, gd3.a, triangleData, tempIndex);
                                } else {
                                    float convexityA = vm.calculateConvexity(v[0]);
                                    float convexityB = vm.calculateConvexity(v[1]);
                                    float convexityC = vm.calculateConvexity(v[2]);

                                    // Do an inline calculation of the colour here, to avoid the creation of new objects
                                    float redA = 0f;
                                    float greenA;
                                    float blueA = 0f;

                                    if (convexityA < .5) {
                                        greenA = convexityA / .5f;
                                        blueA = (1f - greenA);
                                    } else {
                                        redA = (convexityA - .5f) / .5f;
                                        greenA = (1f - redA);
                                    }

                                    float redB = 0f;
                                    float greenB;
                                    float blueB = 0f;

                                    if (convexityB < .5) {
                                        greenB = convexityB / .5f;
                                        blueB = (1f - greenB);
                                    } else {
                                        redB = (convexityB - .5f) / .5f;
                                        greenB = (1f - redB);
                                    }

                                    float redC = 0f;
                                    float greenC;
                                    float blueC = 0f;

                                    if (convexityC < .5) {
                                        greenC = convexityC / .5f;
                                        blueC = (1f - greenC);
                                    } else {
                                        redC = (convexityC - .5f) / .5f;
                                        greenC = (1f - redC);
                                    }

                                    colourise(0, 1, redA, greenA, blueA, gd3.a, triangleData, tempIndex);
                                    colourise(1, 1, redB, greenB, blueB, gd3.a, triangleData, tempIndex);
                                    colourise(2, 1, redC, greenC, blueC, gd3.a, triangleData, tempIndex);
                                    colourise(3, 1, redA, greenA, blueA, gd3.a, triangleData, tempIndex);
                                    colourise(4, 1, redC, greenC, blueC, gd3.a, triangleData, tempIndex);
                                    colourise(5, 1, redB, greenB, blueB, gd3.a, triangleData, tempIndex);
                                }

                                if (smoothShading) {
                                    normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                    normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                    normal(2, 1, xn3, yn3, zn3, triangleData, tempIndex);
                                    normal(3, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                                    normal(4, 1, -xn3, -yn3, -zn3, triangleData, tempIndex);
                                    normal(5, 1, -xn2, -yn2, -zn2, triangleData, tempIndex);
                                } else {
                                    if (gw.negativeDeterminant) {
                                        normal(0, 3, xn, yn, zn, triangleData, tempIndex);
                                        normal(3, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                    } else {
                                        normal(0, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                        normal(3, 3, xn, yn, zn, triangleData, tempIndex);
                                    }
                                }
                                if (transparent) {
                                    transparentTriangleIndex += 6;
                                } else {
                                    triangleIndex += 6;
                                }
                                continue;
                            }
                            case 3:
                            {
                                pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(3, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(4, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(5, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);


                                switch (gw.winding) {
                                case CW:
                                    if (gw.negativeDeterminant ^ gw.invertNext) {
                                        colourise(0, 3, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd3.a, triangleData, tempIndex);
                                        colourise(3, 3, gd3.r, gd3.g, gd3.b, gd3.a, triangleData, tempIndex);
                                    } else {
                                        colourise(3, 3, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd3.a, triangleData, tempIndex);
                                        colourise(0, 3, gd3.r, gd3.g, gd3.b, gd3.a, triangleData, tempIndex);
                                    }
                                    break;
                                case CCW:
                                    if (gw.negativeDeterminant ^ gw.invertNext) {
                                        colourise(3, 3, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd3.a, triangleData, tempIndex);
                                        colourise(0, 3, gd3.r, gd3.g, gd3.b, gd3.a, triangleData, tempIndex);
                                    } else {
                                        colourise(0, 3, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd3.a, triangleData, tempIndex);
                                        colourise(3, 3, gd3.r, gd3.g, gd3.b, gd3.a, triangleData, tempIndex);
                                    }
                                    break;
                                case NOCERTIFY:
                                    colourise(0, 6, Colour.bfcUncertifiedColourR, Colour.bfcUncertifiedColourG, Colour.bfcUncertifiedColourB, gd3.a, triangleData, tempIndex);
                                    break;
                                default:
                                    break;
                                }
                                if (smoothShading) {
                                    normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                    normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                    normal(2, 1, xn3, yn3, zn3, triangleData, tempIndex);
                                    normal(3, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                                    normal(4, 1, -xn3, -yn3, -zn3, triangleData, tempIndex);
                                    normal(5, 1, -xn2, -yn2, -zn2, triangleData, tempIndex);
                                } else {
                                    if (gw.negativeDeterminant) {
                                        normal(0, 3, xn, yn, zn, triangleData, tempIndex);
                                        normal(3, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                    } else {
                                        normal(0, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                        normal(3, 3, xn, yn, zn, triangleData, tempIndex);
                                    }
                                }
                                if (transparent) {
                                    transparentTriangleIndex += 6;
                                } else {
                                    triangleIndex += 6;
                                }
                                continue;
                            }
                            case 4:
                            {
                                colourise(0, 3, gd3.r, gd3.g, gd3.b, gd3.a, triangleData, tempIndex);

                                switch (gw.winding) {
                                case CW:
                                    if (smoothShading) {
                                        if (gw.negativeDeterminant ^ gw.invertNext) {
                                            normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                            normal(1, 1, xn3, yn3, zn3, triangleData, tempIndex);
                                            normal(2, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                        } else {
                                            normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                            normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                            normal(2, 1, xn3, yn3, zn3, triangleData, tempIndex);
                                        }
                                    } else {
                                        if (gw.invertNext) {
                                            normal(0, 3, xn, yn, zn, triangleData, tempIndex);
                                        } else {
                                            normal(0, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                        }
                                    }
                                    if (gw.negativeDeterminant ^ gw.invertNext) {
                                        pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                        pointAt(1, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                        pointAt(2, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                    } else {
                                        pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                        pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                        pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    }
                                    break;
                                case CCW:
                                    if (smoothShading) {
                                        if (gw.negativeDeterminant ^ gw.invertNext) {
                                            normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                            normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                            normal(2, 1, xn3, yn3, zn3, triangleData, tempIndex);
                                        } else {
                                            normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                            normal(1, 1, xn3, yn3, zn3, triangleData, tempIndex);
                                            normal(2, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                        }
                                    } else {
                                        if (gw.invertNext) {
                                            normal(0, 3, -xn, -yn, -zn, triangleData, tempIndex);
                                        } else {
                                            normal(0, 3, xn, yn, zn, triangleData, tempIndex);
                                        }
                                    }
                                    if (gw.negativeDeterminant ^ gw.invertNext) {
                                        pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                        pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                        pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    } else {
                                        pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                        pointAt(1, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                        pointAt(2, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                    }
                                    break;
                                case NOCERTIFY:
                                    pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                    pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                    pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    colourise(0, 3, 0f, 0f, 0f, 0f, triangleData, tempIndex);
                                    break;
                                default:
                                    break;
                                }
                                if (transparent) {
                                    transparentTriangleIndex += 3;
                                } else {
                                    triangleIndex += 3;
                                }
                                continue;
                            }
                            default:
                                continue;
                            }
                        } else {
                            lineIndex += gd3.insertProtractor(v, lineData, lineIndex);
                        }
                        continue;
                    case 4:
                        v = vertexMap.get(gd);
                        GData4 gd4 = (GData4) gd;
                        final boolean transparent = gd4.a < 1f;
                        int tempIndex = triangleIndex;
                        if (transparent) {
                            tempIndex = transparentTriangleIndex;
                        }

                        if (smoothShading) {
                            if ((normal = normalMap.get(gd)) != null) {
                                xn1 = normal[0];
                                yn1 = normal[1];
                                zn1 = normal[2];
                                xn2 = xn1; yn2 = yn1; zn2 = zn1;
                                xn3 = xn1; yn3 = yn1; zn3 = zn1;
                                xn4 = xn1; yn4 = yn1; zn4 = zn1;
                            } else {
                                final Vector3f[] normals = vertexNormals.get(gd);
                                {
                                    final Vector3f n = normals[0];
                                    xn1 = n.x;
                                    yn1 = n.y;
                                    zn1 = n.z;
                                }
                                {
                                    final Vector3f n = normals[1];
                                    xn2 = n.x;
                                    yn2 = n.y;
                                    zn2 = n.z;
                                }
                                {
                                    final Vector3f n = normals[2];
                                    xn3 = n.x;
                                    yn3 = n.y;
                                    zn3 = n.z;
                                }
                                {
                                    final Vector3f n = normals[3];
                                    xn4 = n.x;
                                    yn4 = n.y;
                                    zn4 = n.z;
                                }
                            }
                        } else {
                            if ((normal = normalMap.get(gd)) != null) {
                                xn = normal[0];
                                yn = normal[1];
                                zn = normal[2];
                            } else {
                                nv.x = gd4.xn;
                                nv.y = gd4.yn;
                                nv.z = gd4.zn;
                                nv.w = 1f;
                                Matrix4f loc = matrixMap.get(gd4.parent);
                                Matrix4f.transform(loc, nv, nv);
                                xn = nv.x;
                                yn = nv.y;
                                zn = nv.z;
                            }
                        }

                        if (drawWireframe || meshLines && (subfileMeshLines || mainFileContent.contains(gw.data))) {
                            pointAt7(0, v[0].x, v[0].y, v[0].z, tempLineData, tempLineIndex);
                            pointAt7(1, v[1].x, v[1].y, v[1].z, tempLineData, tempLineIndex);
                            pointAt7(2, v[1].x, v[1].y, v[1].z, tempLineData, tempLineIndex);
                            pointAt7(3, v[2].x, v[2].y, v[2].z, tempLineData, tempLineIndex);
                            pointAt7(4, v[2].x, v[2].y, v[2].z, tempLineData, tempLineIndex);
                            pointAt7(5, v[3].x, v[3].y, v[3].z, tempLineData, tempLineIndex);
                            pointAt7(6, v[3].x, v[3].y, v[3].z, tempLineData, tempLineIndex);
                            pointAt7(7, v[0].x, v[0].y, v[0].z, tempLineData, tempLineIndex);
                            colourise7(0, 8, Colour.meshlineColourR, Colour.meshlineColourG, Colour.meshlineColourB, 7f, tempLineData, tempLineIndex);
                            tempLineIndex += 8;
                        }

                        int tmpRenderMode = renderMode;
                        if (tmpRenderMode < 6  && tmpRenderMode > 1 && gw.noclip) {
                            tmpRenderMode = 0;
                        }
                        switch (tmpRenderMode) {
                        case -1:
                            continue;
                        case 0:
                        {
                            pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                            pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                            pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(3, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(4, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                            pointAt(5, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);

                            pointAt(6, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                            pointAt(7, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                            pointAt(8, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(9, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(10, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                            pointAt(11, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);

                            colourise(0, 12, gd4.r, gd4.g, gd4.b, gd4.a, triangleData, tempIndex);
                            if (smoothShading) {
                                normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                normal(2, 2, xn3, yn3, zn3, triangleData, tempIndex);
                                normal(4, 1, xn4, yn4, zn4, triangleData, tempIndex);
                                normal(5, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                normal(6, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                                normal(7, 1, -xn4, -yn4, -zn4, triangleData, tempIndex);
                                normal(8, 2, -xn3, -yn3, -zn3, triangleData, tempIndex);
                                normal(10, 1, -xn2, -yn2, -zn2, triangleData, tempIndex);
                                normal(11, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                            } else {
                                if (gw.negativeDeterminant) {
                                    normal(0, 6, xn, yn, zn, triangleData, tempIndex);
                                    normal(6, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                } else {
                                    normal(0, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                    normal(6, 6, xn, yn, zn, triangleData, tempIndex);
                                }
                            }
                            if (transparent) {
                                transparentTriangleIndex += 12;
                            } else {
                                triangleIndex += 12;
                            }
                            continue;
                        }
                        case 1, 9:
                        {
                            final float r;
                            final float g;
                            final float b;
                            if (tmpRenderMode == 1) {
                                r = MathHelper.randomFloat(gd4.id, 0);
                                g = MathHelper.randomFloat(gd4.id, 1);
                                b = MathHelper.randomFloat(gd4.id, 2);
                            } else {
                                final int id = gd4.parent == View.DUMMY_REFERENCE ? gd4.id : gd4.parent.firstRef.id;
                                r = MathHelper.randomFloat(id, 0);
                                g = MathHelper.randomFloat(id, 1);
                                b = MathHelper.randomFloat(id, 2);
                            }

                            pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                            pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                            pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(3, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(4, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                            pointAt(5, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);

                            pointAt(6, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                            pointAt(7, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                            pointAt(8, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(9, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(10, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                            pointAt(11, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);

                            colourise(0, 12, r, g, b, gd4.a, triangleData, tempIndex);
                            if (smoothShading) {
                                normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                normal(2, 2, xn3, yn3, zn3, triangleData, tempIndex);
                                normal(4, 1, xn4, yn4, zn4, triangleData, tempIndex);
                                normal(5, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                normal(6, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                                normal(7, 1, -xn4, -yn4, -zn4, triangleData, tempIndex);
                                normal(8, 2, -xn3, -yn3, -zn3, triangleData, tempIndex);
                                normal(10, 1, -xn2, -yn2, -zn2, triangleData, tempIndex);
                                normal(11, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                            } else {
                                if (gw.negativeDeterminant) {
                                    normal(0, 6, xn, yn, zn, triangleData, tempIndex);
                                    normal(6, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                } else {
                                    normal(0, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                    normal(6, 6, xn, yn, zn, triangleData, tempIndex);
                                }
                            }
                            if (transparent) {
                                transparentTriangleIndex += 12;
                            } else {
                                triangleIndex += 12;
                            }
                            continue;
                        }
                        case 2, 6:
                        {
                            pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                            pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                            pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(3, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(4, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                            pointAt(5, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);

                            pointAt(6, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                            pointAt(7, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                            pointAt(8, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(9, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(10, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                            pointAt(11, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);

                            switch (gw.winding) {
                            case CW:
                                if (gw.invertNext  ^ gw.negativeDeterminant) {
                                    colourise(6, 6, Colour.bfcFrontColourR, Colour.bfcFrontColourG, Colour.bfcFrontColourB, gd4.a, triangleData, tempIndex);
                                    colourise(0, 6, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd4.a, triangleData, tempIndex);
                                } else {
                                    colourise(0, 6, Colour.bfcFrontColourR, Colour.bfcFrontColourG, Colour.bfcFrontColourB, gd4.a, triangleData, tempIndex);
                                    colourise(6, 6, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd4.a, triangleData, tempIndex);
                                }
                                break;
                            case CCW:
                                if (gw.invertNext  ^ gw.negativeDeterminant) {
                                    colourise(0, 6, Colour.bfcFrontColourR, Colour.bfcFrontColourG, Colour.bfcFrontColourB, gd4.a, triangleData, tempIndex);
                                    colourise(6, 6, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd4.a, triangleData, tempIndex);
                                } else {
                                    colourise(6, 6, Colour.bfcFrontColourR, Colour.bfcFrontColourG, Colour.bfcFrontColourB, gd4.a, triangleData, tempIndex);
                                    colourise(0, 6, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd4.a, triangleData, tempIndex);
                                }
                                break;
                            case NOCERTIFY:
                                colourise(0, 12, Colour.bfcUncertifiedColourR, Colour.bfcUncertifiedColourG, Colour.bfcUncertifiedColourB, gd4.a, triangleData, tempIndex);
                                break;
                            default:
                                break;
                            }
                            if (smoothShading) {
                                normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                normal(2, 2, xn3, yn3, zn3, triangleData, tempIndex);
                                normal(4, 1, xn4, yn4, zn4, triangleData, tempIndex);
                                normal(5, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                normal(6, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                                normal(7, 1, -xn4, -yn4, -zn4, triangleData, tempIndex);
                                normal(8, 2, -xn3, -yn3, -zn3, triangleData, tempIndex);
                                normal(10, 1, -xn2, -yn2, -zn2, triangleData, tempIndex);
                                normal(11, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                            } else {
                                if (gw.negativeDeterminant) {
                                    normal(0, 6, xn, yn, zn, triangleData, tempIndex);
                                    normal(6, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                } else {
                                    normal(0, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                    normal(6, 6, xn, yn, zn, triangleData, tempIndex);
                                }
                            }
                            if (transparent) {
                                transparentTriangleIndex += 12;
                            } else {
                                triangleIndex += 12;
                            }
                            continue;
                        }
                        case 7, 8:
                        {
                            pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                            pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                            pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(3, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(4, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                            pointAt(5, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);

                            pointAt(6, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                            pointAt(7, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                            pointAt(8, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(9, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(10, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                            pointAt(11, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);

                            if (tmpRenderMode == 7) {
                                final double angle = gd4.calculateAngle();
                                double delta = Threshold.coplanarityAngleError - Threshold.coplanarityAngleWarning;
                                if (Math.abs(delta) < 0.0001) delta = 1.0;
                                float f = angle >= Threshold.coplanarityAngleError ? 1f : angle < Threshold.coplanarityAngleWarning ? 0f :
                                    Math.min((float) ((angle - Threshold.coplanarityAngleWarning) / delta / 2.7 + .5), 1f);

                                float r = 0f;
                                float g;
                                float b = 0f;

                                if (f < .5) {
                                    g = f / .5f;
                                    b = (1f - g);
                                } else {
                                    r = (f - .5f) / .5f;
                                    g = (1f - r);
                                }

                                colourise(0, 12, r, g, b, gd4.a, triangleData, tempIndex);
                            } else {
                                float convexityA = vm.calculateConvexity(v[0]);
                                float convexityB = vm.calculateConvexity(v[1]);
                                float convexityC = vm.calculateConvexity(v[2]);
                                float convexityD = vm.calculateConvexity(v[3]);

                                // Do an inline calculation of the colour here, to avoid the creation of new objects

                                float redA = 0f;
                                float greenA;
                                float blueA = 0f;

                                if (convexityA < .5) {
                                    greenA = convexityA / .5f;
                                    blueA = (1f - greenA);
                                } else {
                                    redA = (convexityA - .5f) / .5f;
                                    greenA = (1f - redA);
                                }

                                float redB = 0f;
                                float greenB;
                                float blueB = 0f;

                                if (convexityB < .5) {
                                    greenB = convexityB / .5f;
                                    blueB = (1f - greenB);
                                } else {
                                    redB = (convexityB - .5f) / .5f;
                                    greenB = (1f - redB);
                                }

                                float redC = 0f;
                                float greenC;
                                float blueC = 0f;

                                if (convexityC < .5) {
                                    greenC = convexityC / .5f;
                                    blueC = (1f - greenC);
                                } else {
                                    redC = (convexityC - .5f) / .5f;
                                    greenC = (1f - redC);
                                }

                                float redD = 0f;
                                float greenD;
                                float blueD = 0f;

                                if (convexityD < .5) {
                                    greenD = convexityD / .5f;
                                    blueD = (1f - greenD);
                                } else {
                                    redD = (convexityD - .5f) / .5f;
                                    greenD = (1f - redD);
                                }

                                colourise(0, 1, redA, greenA, blueA, gd4.a, triangleData, tempIndex);
                                colourise(1, 1, redB, greenB, blueB, gd4.a, triangleData, tempIndex);
                                colourise(2, 1, redC, greenC, blueC, gd4.a, triangleData, tempIndex);
                                colourise(3, 1, redC, greenC, blueC, gd4.a, triangleData, tempIndex);
                                colourise(4, 1, redD, greenD, blueD, gd4.a, triangleData, tempIndex);
                                colourise(5, 1, redA, greenA, blueA, gd4.a, triangleData, tempIndex);

                                colourise(6, 1, redA, greenA, blueA, gd4.a, triangleData, tempIndex);
                                colourise(7, 1, redD, greenD, blueD, gd4.a, triangleData, tempIndex);
                                colourise(8, 1, redC, greenC, blueC, gd4.a, triangleData, tempIndex);
                                colourise(9, 1, redC, greenC, blueC, gd4.a, triangleData, tempIndex);
                                colourise(10, 1, redB, greenB, blueB, gd4.a, triangleData, tempIndex);
                                colourise(11, 1, redA, greenA, blueA, gd4.a, triangleData, tempIndex);
                            }

                            if (smoothShading) {
                                normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                normal(2, 2, xn3, yn3, zn3, triangleData, tempIndex);
                                normal(4, 1, xn4, yn4, zn4, triangleData, tempIndex);
                                normal(5, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                normal(6, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                                normal(7, 1, -xn4, -yn4, -zn4, triangleData, tempIndex);
                                normal(8, 2, -xn3, -yn3, -zn3, triangleData, tempIndex);
                                normal(10, 1, -xn2, -yn2, -zn2, triangleData, tempIndex);
                                normal(11, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                            } else {
                                if (gw.negativeDeterminant) {
                                    normal(0, 6, xn, yn, zn, triangleData, tempIndex);
                                    normal(6, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                } else {
                                    normal(0, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                    normal(6, 6, xn, yn, zn, triangleData, tempIndex);
                                }
                            }
                            if (transparent) {
                                transparentTriangleIndex += 12;
                            } else {
                                triangleIndex += 12;
                            }
                            continue;
                        }
                        case 3:
                        {
                            pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                            pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                            pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(3, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(4, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                            pointAt(5, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);

                            pointAt(6, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                            pointAt(7, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                            pointAt(8, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(9, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                            pointAt(10, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                            pointAt(11, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);

                            switch (gw.winding) {
                            case CW:
                                if (gw.invertNext  ^ gw.negativeDeterminant) {
                                    colourise(6, 6, gd4.r, gd4.g, gd4.b, gd4.a, triangleData, tempIndex);
                                    colourise(0, 6, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd4.a, triangleData, tempIndex);
                                } else {
                                    colourise(0, 6, gd4.r, gd4.g, gd4.b, gd4.a, triangleData, tempIndex);
                                    colourise(6, 6, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd4.a, triangleData, tempIndex);
                                }
                                break;
                            case CCW:
                                if (gw.invertNext  ^ gw.negativeDeterminant) {
                                    colourise(0, 6, gd4.r, gd4.g, gd4.b, gd4.a, triangleData, tempIndex);
                                    colourise(6, 6, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd4.a, triangleData, tempIndex);
                                } else {
                                    colourise(6, 6, gd4.r, gd4.g, gd4.b, gd4.a, triangleData, tempIndex);
                                    colourise(0, 6, Colour.bfcBackColourR, Colour.bfcBackColourG, Colour.bfcBackColourB, gd4.a, triangleData, tempIndex);
                                }
                                break;
                            case NOCERTIFY:
                                colourise(0, 12, Colour.bfcUncertifiedColourR, Colour.bfcUncertifiedColourG, Colour.bfcUncertifiedColourB, gd4.a, triangleData, tempIndex);
                                break;
                            default:
                                break;
                            }
                            if (smoothShading) {
                                normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                normal(2, 2, xn3, yn3, zn3, triangleData, tempIndex);
                                normal(4, 1, xn4, yn4, zn4, triangleData, tempIndex);
                                normal(5, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                normal(6, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                                normal(7, 1, -xn4, -yn4, -zn4, triangleData, tempIndex);
                                normal(8, 2, -xn3, -yn3, -zn3, triangleData, tempIndex);
                                normal(10, 1, -xn2, -yn2, -zn2, triangleData, tempIndex);
                                normal(11, 1, -xn1, -yn1, -zn1, triangleData, tempIndex);
                            } else {
                                if (gw.negativeDeterminant) {
                                    normal(0, 6, xn, yn, zn, triangleData, tempIndex);
                                    normal(6, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                } else {
                                    normal(0, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                    normal(6, 6, xn, yn, zn, triangleData, tempIndex);
                                }
                            }
                            if (transparent) {
                                transparentTriangleIndex += 12;
                            } else {
                                triangleIndex += 12;
                            }
                            continue;
                        }
                        case 4:
                        {
                            colourise(0, 6, gd4.r, gd4.g, gd4.b, gd4.a, triangleData, tempIndex);
                            switch (gw.winding) {
                            case CW:
                                if (smoothShading) {
                                    if (gw.invertNext ^ gw.negativeDeterminant) {
                                        normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                        normal(1, 1, xn4, yn4, zn4, triangleData, tempIndex);
                                        normal(2, 2, xn3, yn3, zn3, triangleData, tempIndex);
                                        normal(4, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                        normal(5, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                    } else {
                                        normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                        normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                        normal(2, 2, xn3, yn3, zn3, triangleData, tempIndex);
                                        normal(4, 1, xn4, yn4, zn4, triangleData, tempIndex);
                                        normal(5, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                    }
                                } else {
                                    if (gw.invertNext) {
                                        normal(0, 6, xn, yn, zn, triangleData, tempIndex);
                                    } else {
                                        normal(0, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                    }
                                }
                                if (gw.invertNext ^ gw.negativeDeterminant) {
                                    pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                    pointAt(1, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                                    pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    pointAt(3, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    pointAt(4, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                    pointAt(5, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                } else {
                                    pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                    pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                    pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    pointAt(3, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    pointAt(4, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                                    pointAt(5, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                }
                                break;
                            case CCW:
                                if (smoothShading) {
                                    if (gw.invertNext ^ gw.negativeDeterminant) {
                                        normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                        normal(1, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                        normal(2, 2, xn3, yn3, zn3, triangleData, tempIndex);
                                        normal(4, 1, xn4, yn4, zn4, triangleData, tempIndex);
                                        normal(5, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                    } else {
                                        normal(0, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                        normal(1, 1, xn4, yn4, zn4, triangleData, tempIndex);
                                        normal(2, 2, xn3, yn3, zn3, triangleData, tempIndex);
                                        normal(4, 1, xn2, yn2, zn2, triangleData, tempIndex);
                                        normal(5, 1, xn1, yn1, zn1, triangleData, tempIndex);
                                    }
                                } else {
                                    if (gw.invertNext) {
                                        normal(0, 6, -xn, -yn, -zn, triangleData, tempIndex);
                                    } else {
                                        normal(0, 6, xn, yn, zn, triangleData, tempIndex);
                                    }
                                }
                                if (gw.invertNext ^ gw.negativeDeterminant) {
                                    pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                    pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                    pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    pointAt(3, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    pointAt(4, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                                    pointAt(5, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                } else {
                                    pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                    pointAt(1, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                                    pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    pointAt(3, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                    pointAt(4, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                    pointAt(5, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                }
                                break;
                            case NOCERTIFY:
                                colourise(0, 6, 0f, 0f, 0f, 0f, triangleData, tempIndex);
                                pointAt(0, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                pointAt(1, v[1].x, v[1].y, v[1].z, triangleData, tempIndex);
                                pointAt(2, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(3, v[2].x, v[2].y, v[2].z, triangleData, tempIndex);
                                pointAt(4, v[3].x, v[3].y, v[3].z, triangleData, tempIndex);
                                pointAt(5, v[0].x, v[0].y, v[0].z, triangleData, tempIndex);
                                break;
                            default:
                                break;
                            }
                            if (transparent) {
                                transparentTriangleIndex += 6;
                            } else {
                                triangleIndex += 6;
                            }
                            continue;
                        }
                        default:
                            continue;
                        }
                    case 5:
                        if (hideCondlines || hiQualityEdges) {
                            continue;
                        }
                        GData5 gd5 = (GData5) gd;
                        v = vertexMap.get(gd);
                        pointAt15(0, v[0].x, v[0].y, v[0].z, condlineData, condlineIndex);
                        pointAt15(1, v[1].x, v[1].y, v[1].z, condlineData, condlineIndex);
                        controlPointAt15(0, 0, v[1].x, v[1].y, v[1].z, condlineData, condlineIndex);
                        controlPointAt15(0, 1, v[2].x, v[2].y, v[2].z, condlineData, condlineIndex);
                        controlPointAt15(0, 2, v[3].x, v[3].y, v[3].z, condlineData, condlineIndex);
                        controlPointAt15(1, 0, v[0].x, v[0].y, v[0].z, condlineData, condlineIndex);
                        controlPointAt15(1, 1, v[2].x, v[2].y, v[2].z, condlineData, condlineIndex);
                        controlPointAt15(1, 2, v[3].x, v[3].y, v[3].z, condlineData, condlineIndex);
                        if (condlineMode) {
                            if (gd5.wasShown()) {
                                colourise15(0, 2, Colour.condlineShownColourR, Colour.condlineShownColourG, Colour.condlineShownColourB, condlineData, condlineIndex);
                            } else {
                                colourise15(0, 2, Colour.condlineHiddenColourR, Colour.condlineHiddenColourG, Colour.condlineHiddenColourB, condlineData, condlineIndex);
                            }
                        } else {
                            if (renderMode != 1 && renderMode != 9) {
                                colourise15(0, 2, gd5.r, gd5.g, gd5.b, condlineData, condlineIndex);
                            } else if (renderMode == 1) {
                                final float r = MathHelper.randomFloat(gd5.id, 0);
                                final float g = MathHelper.randomFloat(gd5.id, 1);
                                final float b = MathHelper.randomFloat(gd5.id, 2);
                                colourise15(0, 2, r, g, b, condlineData, condlineIndex);
                            } else if (renderMode == 9) {
                                final int id = gd5.parent == View.DUMMY_REFERENCE ? gd5.id : gd5.parent.firstRef.id;
                                final float r = MathHelper.randomFloat(id, 0);
                                final float g = MathHelper.randomFloat(id, 1);
                                final float b = MathHelper.randomFloat(id, 2);
                                colourise15(0, 2, r, g, b, condlineData, condlineIndex);
                            }
                        }
                        condlineIndex += 2;
                        continue;
                    default:
                        continue;
                    }
                }

                if (drawStudLogo) {
                    lock.lock();
                    stud1MatricesResult = stud1Matrices;
                    stud2MatricesResult = stud2Matrices;
                    lock.unlock();
                }

                if (vertexMap2.size() != vertexMap.size() || !dataToRemove.isEmpty() || isTransforming) {
                    for (GData gd : dataToRemove) {
                        vertexMap.remove(gd);
                        vertexMap2.remove(gd);
                    }
                    vertexMap2.putAll(vertexMap);
                    sharedVertexMap = vertexMap2;
                }
                lock.lock();
                images = pngImages;
                distanceMeters = tmpDistanceMeters;
                protractors = tmpProtractors;
                dataTriangles = triangleData;
                solidTriangleSize = triangleVertexCount;
                transparentTriangleSize = transparentTriangleVertexCount;
                transparentTriangleOffset = triangleVertexCount;
                vertexSize = localVerticesSize;
                selectedVerticesSize = Math.min(localSelectedVerticesSize, localVerticesSize);
                dataVertices = vertexData;
                lineSize = lineVertexCount;
                dataLines = lineData;
                dataHiQualityLines = hiQualityEdgeData;
                dataHiQualityLineIndices = hiQualityEdgeIndices;
                condlineSize = condlineVertexCount;
                dataCondlines = condlineData;
                tempLineSize = tempLineVertexCount;
                dataTempLines = tempLineData;
                selectionSize = selectionLineVertexCount;
                dataSelectionLines = selectionLineData;
                dataSelectionCSG = tmpCsgSelectionData;
                selectionCSGsize = csgSelectionVertexSize;
                lock.unlock();

            } catch (Exception ex) {
                if (NLogger.debugging) {
                    NLogger.debug(GL33ModelRenderer.class,"Exception: " + ex.getMessage()); //$NON-NLS-1$
                }
            } finally {
                staticLock.unlock();
            }
            if (idCount.incrementAndGet() >= idList.size()) {
                idCount.set(0);
            }
        }
        idCount.set(0);
        idList.remove(myID);
        idCount.set(0);
    }

    public void stop() {
        isRunning.set(false);
    }

    public void dispose() {
        isRunning.set(false);
        GL30.glDeleteVertexArrays(vao);
        GL15.glDeleteBuffers(vbo);
        GL30.glDeleteVertexArrays(vaoVertices);
        GL15.glDeleteBuffers(vboVertices);
        GL30.glDeleteVertexArrays(vaoLines);
        GL15.glDeleteBuffers(vboLines);
        GL30.glDeleteVertexArrays(vaoTempLines);
        GL15.glDeleteBuffers(vboTempLines);
        GL30.glDeleteVertexArrays(vaoSelectionLines);
        GL15.glDeleteBuffers(vboSelectionLines);
        GL30.glDeleteVertexArrays(vaoCondlines);
        GL15.glDeleteBuffers(vboCondlines);
        GL15.glDeleteBuffers(vboCondlinesIndices);
        GL30.glDeleteVertexArrays(vaoCSG);
        GL15.glDeleteBuffers(vboCSG);
        GL30.glDeleteVertexArrays(vaoStudLogo1);
        GL15.glDeleteBuffers(vboStudLogo1);
        GL30.glDeleteVertexArrays(vaoStudLogo2);
        GL15.glDeleteBuffers(vboStudLogo2);
    }

    private int ts;
    private int ss;
    private int to;
    private int ls;
    private int tls;
    private int sls;
    private int toCSG;
    private int tsCSG;

    public void draw(GLMatrixStack stack, GLShader mainShader, GLShader lineShader, GLShader condlineShader, GLShader condlineShader2, GLShader glyphShader, boolean drawSolidMaterials) {

        Matrix4f vm = c3d.getViewport();
        Matrix4f ivm = c3d.getViewportInverse();

        if (dataTriangles == null || dataLines == null || dataVertices == null) {
            return;
        }

        final float zoom = c3d.getZoomLevel();
        final boolean drawLines = View.lineWidthGL > 0.01f;
        final boolean studlogo = c3d.isShowingLogo();
        final int renderMode = AddToolItem.isAddingCondlines() ? 6 : c3d.getRenderMode();

        if (c3d.isLightOn()) {
            mainShader.setFactor(.9f);
        } else {
            mainShader.setFactor(1f);
        }

        // Draw CSG VAOs here
        if (usesCSG) {
            if (drawSolidMaterials) {

                GL30.glBindVertexArray(vaoCSG);
                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboCSG);
                lock.lock();
                // I can't use glBufferSubData() it creates a memory leak!!!
                GL15.glBufferData(GL15.GL_ARRAY_BUFFER, dataCSG, GL15.GL_STATIC_DRAW);
                final int ssCSG = solidCSGsize;
                toCSG = transparentCSGoffset;
                tsCSG = transparentCSGsize;
                lock.unlock();

                GL20.glEnableVertexAttribArray(0);
                GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, 0);

                GL20.glEnableVertexAttribArray(1);
                GL20.glVertexAttribPointer(1, 3, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, 3 * 4l);

                GL20.glEnableVertexAttribArray(2);
                GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, (3 + 3) * 4l);

                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);

                // Transparent and solid parts are at a different location in the buffer
                GL11.glDrawArrays(GL11.GL_TRIANGLES, 0, ssCSG);
            } else {
                GL30.glBindVertexArray(vaoCSG);
                GL11.glDrawArrays(GL11.GL_TRIANGLES, toCSG, tsCSG);
            }
        }



        if (drawSolidMaterials) {

            GL30.glBindVertexArray(vao);
            GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vbo);
            lock.lock();
            // I can't use glBufferSubData() it creates a memory leak!!!
            GL15.glBufferData(GL15.GL_ARRAY_BUFFER, dataTriangles, GL15.GL_STATIC_DRAW);
            ss = solidTriangleSize;
            to = transparentTriangleOffset;
            ts = transparentTriangleSize;
            ls = lineSize;
            tls = tempLineSize;
            sls = selectionSize;
            lock.unlock();

            GL20.glEnableVertexAttribArray(0);
            GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, 0);

            GL20.glEnableVertexAttribArray(1);
            GL20.glVertexAttribPointer(1, 3, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, 3 * 4l);

            GL20.glEnableVertexAttribArray(2);
            GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 3 + 4) * 4, (3 + 3) * 4l);

            GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        }

        if (drawLines && LineThicknessToolItem.hasHiQualityEdges()) {
            mainShader.lightsOff();

            // [0] hi-quality solid lines
            // [1] hi-quality transparent lines
            // [2] hi-quality solid condlines
            // [3] hi-quality transparent condlines
            float[] hiQualityLines;
            float[] hiQualityCondlines;
            int[] hiQualityLineIndices;
            int[] hiQualityCondlineIndices;
            lock.lock();
            if (dataHiQualityLines == null) {
                hiQualityLines = new float[0];
                hiQualityCondlines = new float[0];
                hiQualityLineIndices = new int[0];
                hiQualityCondlineIndices = new int[0];
            } else if (drawSolidMaterials) {
                hiQualityLines = dataHiQualityLines[0];
                hiQualityCondlines = dataHiQualityLines[2];
                hiQualityLineIndices = dataHiQualityLineIndices[0];
                hiQualityCondlineIndices = dataHiQualityLineIndices[2];
            } else {
                hiQualityLines = dataHiQualityLines[1];
                hiQualityCondlines = dataHiQualityLines[3];
                hiQualityLineIndices = dataHiQualityLineIndices[1];
                hiQualityCondlineIndices = dataHiQualityLineIndices[3];
            }
            lock.unlock();

            lineShader.use();
            stack.setShader(lineShader);

            // Draw normal lines first (with a line shader)
            GL20.glUniform1f(lineShader.getUniformLocation("alphaInv"), drawSolidMaterials ? 0f : 0.5f); //$NON-NLS-1$

            GL30.glBindVertexArray(vaoCondlines);
            if (hiQualityLines.length > 0) {
                float[] data = hiQualityLines;
                int[] indices = hiQualityLineIndices;
                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboCondlines);
                GL15.glBufferData(GL15.GL_ARRAY_BUFFER, data, GL15.GL_STATIC_DRAW);
                GL15.glBindBuffer(GL15.GL_ELEMENT_ARRAY_BUFFER, vboCondlinesIndices);
                GL15.glBufferData(GL15.GL_ELEMENT_ARRAY_BUFFER, indices, GL15.GL_STATIC_DRAW);

                // A vertex consists of 6 floats, a triangle of 3 vertices
                final int indexCount = indices.length;

                GL20.glEnableVertexAttribArray(0);
                GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, 6 * 4, 0);
                GL20.glEnableVertexAttribArray(1);
                GL20.glVertexAttribPointer(1, 3, GL11.GL_FLOAT, false, 6 * 4, 3 * 4l);

                Vector4f tr = new Vector4f(vm.m30, vm.m31, vm.m32 + 330f * zoom, 1f);
                Matrix4f.transform(ivm, tr, tr);
                stack.glPushMatrix();
                stack.glTranslatef(tr.x, tr.y, tr.z);

                GL11.glDrawElements(GL11.GL_TRIANGLES, indexCount, GL11.GL_UNSIGNED_INT, 0);

                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
                GL15.glBindBuffer(GL15.GL_ELEMENT_ARRAY_BUFFER, 0);

                stack.glPopMatrix();
            }

            condlineShader2.use();
            stack.setShader(condlineShader2);

            // Draw condlines next
            GL20.glUniform1f(condlineShader2.getUniformLocation("showAll"), c3d.getLineMode() == 1 ? 1f : 0f); //$NON-NLS-1$
            GL20.glUniform1f(condlineShader2.getUniformLocation("condlineMode"), renderMode == 6 ? 1f : 0f); //$NON-NLS-1$
            GL20.glUniform1f(condlineShader2.getUniformLocation("alpha"), drawSolidMaterials ? 1f : 0.5f); //$NON-NLS-1$

            if (hiQualityCondlines.length > 0) {
                float[] data = hiQualityCondlines;
                int[] indices = hiQualityCondlineIndices;
                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboCondlines);
                GL15.glBufferData(GL15.GL_ARRAY_BUFFER, data, GL15.GL_STATIC_DRAW);
                GL15.glBindBuffer(GL15.GL_ELEMENT_ARRAY_BUFFER, vboCondlinesIndices);
                GL15.glBufferData(GL15.GL_ELEMENT_ARRAY_BUFFER, indices, GL15.GL_STATIC_DRAW);

                // A vertex consists of 18 floats, a triangle of 3 vertices
                final int indexCount = indices.length;

                GL20.glEnableVertexAttribArray(0);
                GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, 18 * 4, 0);
                GL20.glEnableVertexAttribArray(1);
                GL20.glVertexAttribPointer(1, 3, GL11.GL_FLOAT, false, 18 * 4, 3 * 4l);
                GL20.glEnableVertexAttribArray(2);
                GL20.glVertexAttribPointer(2, 3, GL11.GL_FLOAT, false, 18 * 4, 6 * 4l);
                GL20.glEnableVertexAttribArray(3);
                GL20.glVertexAttribPointer(3, 3, GL11.GL_FLOAT, false, 18 * 4, 9 * 4l);
                GL20.glEnableVertexAttribArray(4);
                GL20.glVertexAttribPointer(4, 3, GL11.GL_FLOAT, false, 18 * 4, 12 * 4l);
                GL20.glEnableVertexAttribArray(5);
                GL20.glVertexAttribPointer(5, 3, GL11.GL_FLOAT, false, 18 * 4, 15 * 4l);


                Vector4f tr = new Vector4f(vm.m30, vm.m31, vm.m32 + 330f * zoom, 1f);
                Matrix4f.transform(ivm, tr, tr);
                stack.glPushMatrix();
                stack.glTranslatef(tr.x, tr.y, tr.z);

                GL11.glDrawElements(GL11.GL_TRIANGLES, indexCount, GL11.GL_UNSIGNED_INT, 0);

                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
                GL15.glBindBuffer(GL15.GL_ELEMENT_ARRAY_BUFFER, 0);

                stack.glPopMatrix();
            }

            mainShader.use();
            stack.setShader(mainShader);

            if (c3d.isLightOn()) {
                mainShader.lightsOn();
            }
        }

        GL30.glBindVertexArray(vao);

        // Transparent and solid parts are at a different location in the buffer
        if (drawSolidMaterials) {

            GL11.glDrawArrays(GL11.GL_TRIANGLES, 0, ss);
            mainShader.lightsOff();

            if (ls > 0 && drawLines) {
                GL30.glBindVertexArray(vaoLines);
                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboLines);
                lock.lock();
                GL15.glBufferData(GL15.GL_ARRAY_BUFFER, dataLines, GL15.GL_STATIC_DRAW);
                ls = lineSize;
                lock.unlock();

                GL20.glEnableVertexAttribArray(0);
                GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

                GL20.glEnableVertexAttribArray(2);
                GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
                GraphicalDataTools.setLineWidth(View.lineWidthGL);

                Vector4f tr = new Vector4f(vm.m30, vm.m31, vm.m32 + 330f * zoom, 1f);
                Matrix4f.transform(ivm, tr, tr);
                stack.glPushMatrix();
                stack.glTranslatef(tr.x, tr.y, tr.z);
                GL11.glDrawArrays(GL11.GL_LINES, 0, ls);
                stack.glPopMatrix();
            }

            if (studlogo) {

                GraphicalDataTools.setLineWidth(3f);

                stack.glPushMatrix();

                {
                    lock.lock();
                    List<Matrix4f> stud1Matrices = stud1MatricesResult;
                    List<Matrix4f> stud2Matrices = stud2MatricesResult;
                    lock.unlock();
                    GL30.glBindVertexArray(vaoStudLogo1);
                    for (Matrix4f m : stud1Matrices) {
                        stack.glLoadMatrix(m);
                        GL11.glDrawArrays(GL11.GL_LINES, 0, 320);
                    }
                    GL30.glBindVertexArray(vaoStudLogo2);
                    for (Matrix4f m : stud2Matrices) {
                        stack.glLoadMatrix(m);
                        GL11.glDrawArrays(GL11.GL_LINES, 0, 320);
                    }
                }

                stack.glPopMatrix();

                GraphicalDataTools.setLineWidth(1f);
            }

            if (tls > 0) {
                GL30.glBindVertexArray(vaoTempLines);
                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboTempLines);
                lock.lock();
                GL15.glBufferData(GL15.GL_ARRAY_BUFFER, dataTempLines, GL15.GL_STATIC_DRAW);
                tls = tempLineSize;
                lock.unlock();

                GL20.glEnableVertexAttribArray(0);
                GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

                GL20.glEnableVertexAttribArray(2);
                GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
                GraphicalDataTools.setLineWidth(1f);

                Vector4f tr = new Vector4f(vm.m30, vm.m31, vm.m32 + 330f * zoom, 1f);
                Matrix4f.transform(ivm, tr, tr);
                stack.glPushMatrix();
                stack.glTranslatef(tr.x, tr.y, tr.z);
                GL11.glDrawArrays(GL11.GL_LINES, 0, tls);
                stack.glPopMatrix();
            }

            mainShader.setFactor(1f);

        } else {

            GL11.glDrawArrays(GL11.GL_TRIANGLES, to, ts);
            mainShader.lightsOff();
            mainShader.setFactor(1f);

            if (c3d.isShowingVertices()) {
                GL30.glBindVertexArray(vaoVertices);
                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboVertices);
                lock.lock();
                // I can't use glBufferSubData() it creates a memory leak!!!
                GL15.glBufferData(GL15.GL_ARRAY_BUFFER, dataVertices, GL15.GL_STATIC_DRAW);
                final int vs = vertexSize;
                final int svs = selectedVerticesSize;
                lock.unlock();

                GL20.glEnableVertexAttribArray(0);
                GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

                GL20.glEnableVertexAttribArray(2);
                GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);

                if (c3d.isShowingHiddenVertices()) {
                    mainShader.setFactor(.5f);
                    GL11.glDisable(GL11.GL_DEPTH_TEST);
                    GL11.glDrawArrays(GL11.GL_POINTS, 0, vs);
                    GL11.glEnable(GL11.GL_DEPTH_TEST);
                    mainShader.setFactor(1f);
                }

                Vector4f tr = new Vector4f(vm.m30, vm.m31, vm.m32 + 330f * zoom, 1f);
                Matrix4f.transform(ivm, tr, tr);
                stack.glPushMatrix();
                stack.glTranslatef(tr.x, tr.y, tr.z);
                GL11.glDisable(GL11.GL_DEPTH_TEST);
                GL11.glDrawArrays(GL11.GL_POINTS, 0, svs);
                GL11.glEnable(GL11.GL_DEPTH_TEST);
                GL11.glDrawArrays(GL11.GL_POINTS, svs, Math.max(vs - svs, 0));
                stack.glPopMatrix();
            }
        }

        // Draw condlines here
        if (drawSolidMaterials) {
            if (drawLines) {
                condlineShader.use();
                stack.setShader(condlineShader);

                GL20.glUniform1f(condlineShader.getUniformLocation("showAll"), c3d.getLineMode() == 1 ? 1f : 0f); //$NON-NLS-1$
                GL20.glUniform1f(condlineShader.getUniformLocation("condlineMode"), renderMode == 6 ? 1f : 0f); //$NON-NLS-1$

                GL30.glBindVertexArray(vaoCondlines);
                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboCondlines);
                lock.lock();
                GL15.glBufferData(GL15.GL_ARRAY_BUFFER, dataCondlines, GL15.GL_STATIC_DRAW);
                final int cls = condlineSize;
                lock.unlock();

                GL20.glEnableVertexAttribArray(0);
                GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, 15 * 4, 0);
                GL20.glEnableVertexAttribArray(1);
                GL20.glVertexAttribPointer(1, 3, GL11.GL_FLOAT, false, 15 * 4, 3 * 4l);
                GL20.glEnableVertexAttribArray(2);
                GL20.glVertexAttribPointer(2, 3, GL11.GL_FLOAT, false, 15 * 4, 6 * 4l);
                GL20.glEnableVertexAttribArray(3);
                GL20.glVertexAttribPointer(3, 3, GL11.GL_FLOAT, false, 15 * 4, 9 * 4l);
                GL20.glEnableVertexAttribArray(4);
                GL20.glVertexAttribPointer(4, 3, GL11.GL_FLOAT, false, 15 * 4, 12 * 4l);

                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);

                Vector4f tr = new Vector4f(vm.m30, vm.m31, vm.m32 + 330f * zoom, 1f);
                Matrix4f.transform(ivm, tr, tr);
                stack.glPushMatrix();
                stack.glTranslatef(tr.x, tr.y, tr.z);
                GraphicalDataTools.setLineWidth(View.lineWidthGL);
                GL11.glDrawArrays(GL11.GL_LINES, 0, cls);
                stack.glPopMatrix();
                mainShader.use();
                stack.setShader(mainShader);
            }

            // Draw LPE PNG images here
            if (!images.isEmpty()) {
                mainShader.pngModeOn();
                for (GDataPNG png : images) {
                    png.drawGL33(c3d, stack);
                }
                mainShader.pngModeOff();
            }
        } else {

            GL11.glDisable(GL11.GL_DEPTH_TEST);

            // Draw lines from the selection
            if (sls > 0) {
                GL30.glBindVertexArray(vaoSelectionLines);
                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboSelectionLines);
                lock.lock();
                GL15.glBufferData(GL15.GL_ARRAY_BUFFER, dataSelectionLines, GL15.GL_STATIC_DRAW);
                sls = selectionSize;
                lock.unlock();

                GL20.glEnableVertexAttribArray(0);
                GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

                GL20.glEnableVertexAttribArray(2);
                GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);

                GraphicalDataTools.setLineWidth(2f);
                GL11.glDrawArrays(GL11.GL_LINES, 0, sls);
            }

            // Draw lines from the CSG selection
            if (usesCSG) {
                GL30.glBindVertexArray(vaoSelectionLines);
                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, vboSelectionLines);
                lock.lock();
                GL15.glBufferData(GL15.GL_ARRAY_BUFFER, dataSelectionCSG, GL15.GL_STATIC_DRAW);
                final int sCSG = selectionCSGsize;
                lock.unlock();

                GL20.glEnableVertexAttribArray(0);
                GL20.glVertexAttribPointer(0, 3, GL11.GL_FLOAT, false, (3 + 4) * 4, 0);

                GL20.glEnableVertexAttribArray(2);
                GL20.glVertexAttribPointer(2, 4, GL11.GL_FLOAT, false, (3 + 4) * 4, 3 * 4l);

                GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);

                GraphicalDataTools.setLineWidth(2f);
                GL11.glDrawArrays(GL11.GL_LINES, 0, sCSG);
            }

            // Draw glyphs here (distance meters, protractors)
            if (!protractors.isEmpty() || !distanceMeters.isEmpty()) {
                glyphShader.use();
                stack.setShader(glyphShader);
                stack.glPushMatrix();
                GL11.glDisable(GL11.GL_CULL_FACE);
                stack.glMultMatrixf(renderer.getRotationInverse());
                for (GData2 dm : distanceMeters) {
                    Vertex[] verts = sharedVertexMap.get(dm);
                    if (verts != null) {
                        if (verts[0].xp == null || verts[1].xp == null) {
                            dm.drawDistanceGL33(
                                    c3d,
                                    glyphShader,
                                    new BigDecimal(Float.toString(verts[0].x)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[0].y)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[0].z)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[1].x)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[1].y)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[1].z)).scaleByPowerOfTen(-3),
                                    true
                                    );
                        } else {
                            dm.drawDistanceGL33(
                                    c3d,
                                    glyphShader,
                                    verts[0].xp,
                                    verts[0].yp,
                                    verts[0].zp,
                                    verts[1].xp,
                                    verts[1].yp,
                                    verts[1].zp,
                                    false
                                    );
                        }
                    }
                }
                for (GData3 pt : protractors) {
                    Vertex[] verts = sharedVertexMap.get(pt);
                    if (verts != null) {
                        if (verts[0].xp == null || verts[1].xp == null) {
                            pt.drawProtractorGL33(
                                    c3d,
                                    glyphShader,
                                    new BigDecimal(Float.toString(verts[0].x)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[0].y)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[0].z)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[1].x)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[1].y)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[1].z)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[2].x)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[2].y)).scaleByPowerOfTen(-3),
                                    new BigDecimal(Float.toString(verts[2].z)).scaleByPowerOfTen(-3)
                                    );
                        } else {
                            pt.drawProtractorGL33(
                                    c3d,
                                    glyphShader,
                                    verts[0].xp,
                                    verts[0].yp,
                                    verts[0].zp,
                                    verts[1].xp,
                                    verts[1].yp,
                                    verts[1].zp,
                                    verts[2].xp,
                                    verts[2].yp,
                                    verts[2].zp
                                    );
                        }
                    }
                }
                GL11.glEnable(GL11.GL_CULL_FACE);
                stack.glPopMatrix();
                mainShader.use();
                stack.setShader(mainShader);
            }

            GL11.glEnable(GL11.GL_DEPTH_TEST);
        }

        if (c3d.isLightOn()) {
            mainShader.lightsOn();
        }

        GL30.glBindVertexArray(0);
    }

    private boolean loadBFCinfo(
            final List<GDataAndWinding> dataInOrder,
            final List<GDataCSG> csgData,
            final Map<GData, Vertex[]> vertexMap,
            final Map<GData1, Matrix4f> matrixMap, final DatFile df,
            final ThreadsafeHashMap<GData2, Vertex[]> lines,
            final ThreadsafeHashMap<GData3, Vertex[]> triangles,
            final ThreadsafeHashMap<GData4, Vertex[]> quads,
            final ThreadsafeHashMap<GData5, Vertex[]> condlines,
            final boolean drawStudLogo,
            List<GDataPNG> pngImages,
            List<GData2> tmpDistanceMeters,
            List<GData3> tmpProtractors) {

        boolean hasCSG = false;
        Deque<GData> stack = new LinkedList<>();
        Deque<BFC> tempWinding = new LinkedList<>();
        Deque<Boolean> tempInvertNext = new LinkedList<>();
        Deque<Boolean> tempInvertNextFound = new LinkedList<>();
        Deque<Boolean> tempNegativeDeterminant = new LinkedList<>();

        GData gd = df.getDrawChainStart();
        GData backup = gd;

        BFC localWinding = BFC.NOCERTIFY;
        int accumClip = 0;
        boolean globalInvertNext = false;
        boolean globalInvertNextFound = false;
        boolean globalNegativeDeterminant = false;

        // The BFC logic/state machine is not correct yet? (for BFC INVERTNEXT).
        while ((gd = backup.next) != null || !stack.isEmpty()) {
            if (gd == null) {
                if (accumClip > 0) {
                    accumClip--;
                }
                backup = stack.pop();
                localWinding = tempWinding.pop();
                globalInvertNextFound = tempInvertNextFound.pop();
                if (globalInvertNextFound) {
                    globalInvertNext = !tempInvertNext.pop();
                } else {
                    tempInvertNext.pop();
                }
                globalInvertNextFound = false;
                globalNegativeDeterminant = tempNegativeDeterminant.pop();
                continue;
            }
            Vertex[] verts = null;
            backup = gd;
            switch (gd.type()) {
            case 1:
                final GData1 gd1 = (GData1) gd;
                final Matrix4f rotation = new Matrix4f(gd1.productMatrix);
                rotation.m30 = 0f;
                rotation.m31 = 0f;
                rotation.m32 = 0f;
                MatrixOperations.invert(rotation);
                rotation.transpose();
                matrixMap.put(gd1, rotation);
                stack.push(backup);
                tempWinding.push(localWinding);
                tempInvertNext.push(globalInvertNext);
                tempInvertNextFound.push(globalInvertNextFound);
                tempNegativeDeterminant.push(globalNegativeDeterminant);
                if (accumClip > 0) {
                    accumClip++;
                }
                globalInvertNextFound = false;
                localWinding = BFC.NOCERTIFY;
                globalNegativeDeterminant = globalNegativeDeterminant ^ gd1.negativeDeterminant;
                if (drawStudLogo) {
                    dataInOrder.add(new GDataAndWinding(gd, localWinding, globalNegativeDeterminant, globalInvertNext, accumClip));
                }
                backup = gd1.myGData;
                continue;
            case 6:
                if (!tempWinding.isEmpty() && tempWinding.peek() == BFC.NOCERTIFY) {
                    continue;
                }
                if (accumClip > 0) {
                    switch (((GDataBFC) gd).type) {
                    case CCW_CLIP:
                        if (accumClip == 1)
                            accumClip = 0;
                        localWinding = BFC.CCW;
                        continue;
                    case CLIP:
                        if (accumClip == 1)
                            accumClip = 0;
                        continue;
                    case CW_CLIP:
                        if (accumClip == 1)
                            accumClip = 0;
                        localWinding = BFC.CW;
                        continue;
                    default:
                        continue;
                    }
                } else {
                    switch (((GDataBFC) gd).type) {
                    case CCW, CCW_CLIP:
                        localWinding = BFC.CCW;
                        continue;
                    case CW, CW_CLIP:
                        localWinding = BFC.CW;
                        continue;
                    case INVERTNEXT:
                        boolean validState = false;
                        GData g = gd.next;
                        while (g != null && g.type() < 2) {
                            validState = g.type() == 1 && g.visible;
                            if (validState || !g.toString().trim().isEmpty()) {
                                break;
                            }
                            g = g.next;
                        }
                        if (validState) {
                            globalInvertNext = !globalInvertNext;
                            globalInvertNextFound = true;
                        }
                        continue;
                    case NOCERTIFY:
                        localWinding = BFC.NOCERTIFY;
                        continue;
                    case NOCLIP:
                        if (accumClip == 0)
                            accumClip = 1;
                        continue;
                    default:
                        continue;
                    }
                }
            case 2:
                GData2 gd2 = (GData2) gd;
                verts = lines.get(gd2);
                if (verts != null) {
                    if (!gd2.isLine) {
                        tmpDistanceMeters.add(gd2);
                    }
                    vertexMap.put(gd, verts);
                    dataInOrder.add(new GDataAndWinding(gd, localWinding, globalNegativeDeterminant, globalInvertNext, accumClip));
                }
                continue;
            case 3:
                GData3 gd3 = (GData3) gd;
                verts = triangles.get(gd3);
                if (verts != null) {
                    if (!gd3.isTriangle) {
                        tmpProtractors.add(gd3);
                    }
                    vertexMap.put(gd, verts);
                    dataInOrder.add(new GDataAndWinding(gd, localWinding, globalNegativeDeterminant, globalInvertNext, accumClip));
                }
                continue;
            case 4:
                verts = quads.get(gd);
                if (verts != null) {
                    vertexMap.put(gd, verts);
                    dataInOrder.add(new GDataAndWinding(gd, localWinding, globalNegativeDeterminant, globalInvertNext, accumClip));
                }
                continue;
            case 5:
                verts = condlines.get(gd);
                if (verts != null) {
                    vertexMap.put(gd, verts);
                    dataInOrder.add(new GDataAndWinding(gd, localWinding, globalNegativeDeterminant, globalInvertNext, accumClip));
                }
                continue;
            case 8:
                csgData.add((GDataCSG) gd);
                hasCSG = true;
                continue;
            case 10:
                pngImages.add((GDataPNG) gd);
                continue;
            default:
                continue;
            }
        }

        return hasCSG;
    }

    private void normal(int offset, int times, float xn, float yn, float zn,
            float[] vertexData, int i) {
        for (int j = 0; j < times; j++) {
            int pos = (offset + i + j) * 10;
            vertexData[pos + 3] = xn;
            vertexData[pos + 4] = yn;
            vertexData[pos + 5] = zn;
        }
    }

    private void colourise(int offset, int times, float r, float g, float b,
            float a, float[] vertexData, int i) {
        for (int j = 0; j < times; j++) {
            int pos = (offset + i + j) * 10;
            vertexData[pos + 6] = r;
            vertexData[pos + 7] = g;
            vertexData[pos + 8] = b;
            vertexData[pos + 9] = a;
        }
    }

    private void colourise7(int offset, int times, float r, float g, float b,
            float a, float[] vertexData, int i) {
        for (int j = 0; j < times; j++) {
            int pos = (offset + i + j) * 7;
            vertexData[pos + 3] = r;
            vertexData[pos + 4] = g;
            vertexData[pos + 5] = b;
            vertexData[pos + 6] = a;
        }
    }

    private void colourise15(int offset, int times, float r, float g, float b,
            float[] vertexData, int i) {
        for (int j = 0; j < times; j++) {
            int pos = (offset + i + j) * 15;
            vertexData[pos + 12] = r;
            vertexData[pos + 13] = g;
            vertexData[pos + 14] = b;
        }
    }

    private void pointAt(int offset, float x, float y, float z,
            float[] vertexData, int i) {
        int pos = (offset + i) * 10;
        vertexData[pos] = x;
        vertexData[pos + 1] = y;
        vertexData[pos + 2] = z;
    }

    private void pointAt7(int offset, float x, float y, float z,
            float[] vertexData, int i) {
        int pos = (offset + i) * 7;
        vertexData[pos] = x;
        vertexData[pos + 1] = y;
        vertexData[pos + 2] = z;
    }

    private void pointAt15(int offset, float x, float y, float z,
            float[] vertexData, int i) {
        int pos = (offset + i) * 15;
        vertexData[pos] = x;
        vertexData[pos + 1] = y;
        vertexData[pos + 2] = z;
    }

    private void controlPointAt15(int offset, int offset2, float x, float y, float z,
            float[] vertexData, int i) {
        int pos = (offset + i) * 15 + 3 * offset2;
        vertexData[pos + 3] = x;
        vertexData[pos + 4] = y;
        vertexData[pos + 5] = z;
    }
}
