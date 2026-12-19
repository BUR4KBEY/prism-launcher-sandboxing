{
  pkgs,
  ...
}:

{
  env.DEVSHELL_NAME = "prism-launcher-sandboxing";
  languages.java.enable = true;
  languages.java.jdk.package = pkgs.openjdk21;
  languages.java.gradle.enable = true;
  languages.rust.enable = true;
  languages.python.enable = true;
}
