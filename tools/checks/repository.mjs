import { finish, repositoryFiles } from "./files.mjs";
import { logProblems, pinProblems, secretProblems, sideProblems } from "./rules.mjs";

const files = repositoryFiles();
finish(
  "repository",
  [secretProblems, logProblems, sideProblems, pinProblems].flatMap((rule) => files.flatMap(rule)),
);
