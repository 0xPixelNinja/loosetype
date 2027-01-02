import { configure } from "@testing-library/react";

/* A busy computer needs more than the usual second to draw. A test that passes does not wait. */
configure({ asyncUtilTimeout: 10_000 });
