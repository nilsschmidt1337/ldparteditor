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
package org.nschmidt.ldparteditor;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;
import org.lwjgl.util.vector.Matrix;
import org.lwjgl.util.vector.Matrix4f;
import org.nschmidt.ldparteditor.helper.math.MatrixOperations;
import org.nschmidt.ldparteditor.helper.math.RationalMatrix;

@SuppressWarnings("java:S5960")
public class MatrixOperationsTest {

    @Test
    public void testNoInverse() {
        Matrix4f input = Matrix4f.setIdentity(new Matrix4f());
        input.m00 = 0f;
        input.m11 = 0f;
        Matrix4f result = MatrixOperations.invert(input);

        assertTrue(result == input);
        shouldBeUnit(result);
    }

    @Test
    public void testNoInverseCopy() {
        Matrix4f input = Matrix4f.setIdentity(new Matrix4f());
        input.m00 = 0f;
        input.m11 = 0f;
        Matrix4f result = MatrixOperations.invertCopy(input, null);

        assertTrue(result != input);
        shouldBeUnit(result);
    }

    @Test
    public void testNoInverseCopyWithDst() {
        Matrix4f input = Matrix4f.setIdentity(new Matrix4f());
        Matrix4f dest = Matrix4f.setIdentity(new Matrix4f());
        dest.m00 = 0f;
        input.m00 = 0f;
        input.m11 = 0f;
        Matrix4f result = MatrixOperations.invertCopy(input, dest);

        assertTrue(result != input);
        shouldBeUnit(result);
        shouldBeUnit(dest);
    }

    @Test
    public void testUnitInverse() {
        Matrix4f result = MatrixOperations.invert(Matrix4f.setIdentity(new Matrix4f()));
        assertNotNull(result);
        shouldBeUnit(result);
    }

    @Test
    public void testUnitInverseCopy() {
        Matrix4f result = MatrixOperations.invertCopy(Matrix4f.setIdentity(new Matrix4f()), null);
        assertNotNull(result);
        shouldBeUnit(result);
    }

    @Test
    public void testUnitInverseCopyWithDst() {
        Matrix4f dest = Matrix4f.setIdentity(new Matrix4f());
        dest.m00 = 0f;
        Matrix4f result = MatrixOperations.invertCopy(Matrix4f.setIdentity(new Matrix4f()), dest);
        assertNotNull(result);
        shouldBeUnit(result);
        shouldBeUnit(dest);
    }

    @Test(expected = NullPointerException.class)
    public void testInvertNull() {
        Matrix4f input = null;
        MatrixOperations.invert(input);
    }

    @Test
    public void testNoInverseOldBehaviour() {
        Matrix4f input = Matrix4f.setIdentity(new Matrix4f());
        input.m00 = 0f;
        input.m11 = 0f;

        // old implementation did not update 'input'
        Matrix old = input.invert();
        assertNull(old);
        assertEquals("m00", 0f, input.m00, 0f); //$NON-NLS-1$
        assertEquals("m11", 0f, input.m11, 0f); //$NON-NLS-1$

        input = new Matrix4f();
        input.m00 = 0f;
        input.m11 = 0f;

        Matrix4f result = MatrixOperations.invert(input);
        assertNotNull(result);
        assertEquals("m00", 1f, input.m00, 0f); //$NON-NLS-1$
        assertEquals("m11", 1f, input.m11, 0f); //$NON-NLS-1$

        assertTrue(result == input);
        shouldBeUnit(result);
    }

    private void shouldBeUnit(Matrix4f result) {
        assertEquals("m00", 1f, result.m00, 0f); //$NON-NLS-1$
        assertEquals("m01", 0f, result.m01, 0f); //$NON-NLS-1$
        assertEquals("m02", 0f, result.m02, 0f); //$NON-NLS-1$
        assertEquals("m03", 0f, result.m03, 0f); //$NON-NLS-1$

        assertEquals("m10", 0f, result.m10, 0f); //$NON-NLS-1$
        assertEquals("m11", 1f, result.m11, 0f); //$NON-NLS-1$
        assertEquals("m12", 0f, result.m12, 0f); //$NON-NLS-1$
        assertEquals("m13", 0f, result.m13, 0f); //$NON-NLS-1$

        assertEquals("m20", 0f, result.m20, 0f); //$NON-NLS-1$
        assertEquals("m21", 0f, result.m21, 0f); //$NON-NLS-1$
        assertEquals("m22", 1f, result.m22, 0f); //$NON-NLS-1$
        assertEquals("m23", 0f, result.m23, 0f); //$NON-NLS-1$

        assertEquals("m30", 0f, result.m30, 0f); //$NON-NLS-1$
        assertEquals("m31", 0f, result.m31, 0f); //$NON-NLS-1$
        assertEquals("m32", 0f, result.m32, 0f); //$NON-NLS-1$
        assertEquals("m33", 1f, result.m33, 0f); //$NON-NLS-1$
    }

    @Test
    public void testRationalMatrixInverse() {
        RationalMatrix m = new RationalMatrix(Matrix4f.setZero(new Matrix4f()));
        RationalMatrix result = m.invert();

        assertEquals(new RationalMatrix(Matrix4f.setIdentity(new Matrix4f())).toString(), result.toString());
    }
}
