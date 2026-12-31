package org.nschmidt.ldparteditor.dialog.direction;
import java.math.BigDecimal;
import org.eclipse.swt.widgets.Shell;
import org.nschmidt.ldparteditor.helper.Manipulator;
import org.nschmidt.ldparteditor.helper.math.Vector3d;

/** Answers with a direction of a job instead of asking for one. */
public class DirectionDialog {
    public static double[] answer = {0, 0, 0};
    private static Vector3d direction;
    public DirectionDialog(Shell parent, Manipulator mani) { }
    public int open() { return 0; }
    public static Vector3d getDirection() { return direction; }
    public static boolean calculateDirection(Manipulator mani) {
        direction = new Vector3d(new BigDecimal(answer[0]), new BigDecimal(answer[1]), new BigDecimal(answer[2]));
        if (direction.length().signum() == 0) return false;
        direction.normalise(direction);
        return true;
    }
}
