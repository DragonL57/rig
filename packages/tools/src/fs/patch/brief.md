Add, change, delete or move files with a patch, never by writing them from a command, as in:
*** Begin Patch
*** Add File: notes/new.txt
+first line
+second line
*** Update File: src/main.rs
@@ fn main() {
     let a = 1;
-    old(a);
+    new(a);
 }
*** Delete File: old.txt
*** End Patch
- Every line of a new file starts with `+`, and the last line of the patch is `*** End Patch`.
- `*** Move to: <path>` may follow `*** Update File: <path>`. A hunk starts with `@@` (or `@@ <a whole line above the change>`); each of its lines starts with ` ` (kept: three around each change), `-` (removed) or `+` (added).
- Paths are relative to the workspace root. `Add File` does not overwrite a file: change one with `Update File`.
- Read a file before changing it. One patch may change many files, and is applied whole or not at all: one that applied needs no read to check it.
