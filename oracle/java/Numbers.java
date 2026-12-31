import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.math.BigDecimal;
import java.math.RoundingMode;

import org.nschmidt.ldparteditor.enumtype.Threshold;
import org.nschmidt.ldparteditor.helper.math.MathHelper;
import org.nschmidt.ldparteditor.text.Evaluator;

/** Calculates like the original: each line of input is an operation and its operands, each line of output the result. */
public final class Numbers {
    public static void main(String[] args) throws Exception {
        var in = new BufferedReader(new InputStreamReader(System.in));
        for (String line; (line = in.readLine()) != null;) {
            String[] w = line.split("\t");
            String result;
            try {
                result = calculate(w);
            } catch (ArithmeticException | NumberFormatException e) {
                result = "none";
            }
            System.out.println(result);
        }
    }

    private static String calculate(String[] w) {
        if (w[0].equals("formula")) return Evaluator.evalQuick(w[1]);
        if (w[0].equals("fromfloat")) return MathHelper.bigDecimalToString(new BigDecimal(Float.parseFloat(w[1])));
        BigDecimal a = new BigDecimal(w[1], Threshold.MC);
        BigDecimal b = w.length > 2 ? new BigDecimal(w[2], Threshold.MC) : null;
        MathHelper.setPreciseSnap(w[0].equals("fine"));
        return switch (w[0]) {
            case "add" -> MathHelper.bigDecimalToString(a.add(b, Threshold.MC));
            case "sub" -> MathHelper.bigDecimalToString(a.subtract(b, Threshold.MC));
            case "mul" -> MathHelper.bigDecimalToString(a.multiply(b, Threshold.MC));
            case "div" -> MathHelper.bigDecimalToString(a.divide(b, Threshold.MC));
            case "cmp" -> Integer.toString(a.compareTo(b));
            case "places" -> MathHelper.bigDecimalToString(a.setScale(b.intValue(), RoundingMode.HALF_UP));
            case "tidy" -> MathHelper.bigDecimalToString(MathHelper.roundBigDecimalAlways(a));
            case "tidypadded" -> MathHelper.bigDecimalToString(MathHelper.roundBigDecimalAlways(a.setScale(b.intValue(), RoundingMode.HALF_UP)));
            case "fine" -> MathHelper.bigDecimalToString(MathHelper.roundBigDecimal(a));
            case "sqrt" -> MathHelper.bigDecimalToString(MathHelper.sqrt(a));
            case "sin" -> MathHelper.bigDecimalToString(MathHelper.sin(a));
            case "cos" -> MathHelper.bigDecimalToString(MathHelper.cos(a));
            case "float" -> Integer.toHexString(Float.floatToIntBits(a.floatValue()));
            case "double" -> Long.toHexString(Double.doubleToLongBits(a.doubleValue()));
            case "key" -> {
                var vertex = new org.nschmidt.ldparteditor.data.Vertex(a, BigDecimal.ZERO, BigDecimal.ZERO);
                yield Integer.toHexString(Float.floatToIntBits(BigDecimal.valueOf(0).add(new BigDecimal(vertex.x)).setScale(2, RoundingMode.HALF_UP).floatValue()));
            }
            default -> throw new IllegalArgumentException(w[0]);
        };
    }
}
