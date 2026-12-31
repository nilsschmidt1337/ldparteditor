// Does work for the page beside it: gets a packed job, says with numbers from 0 to 1 how far it is, and answers with
// the packed result. Whatever fails reaches the page as an error of this worker, which a rejected promise doesn't do.
import start, { do_job } from "web.js";

const ready = start();
onmessage = ({ data }) => ready.then(() => postMessage(do_job(data, postMessage))).catch((error) => reportError(error));
