// Host-copied fixtures have no APFS document ID. Files assigns one while the
// picker lists the folder, and resolving that fresh ID can fail (fileproviderd:
// "Cannot get URL for item ID localstorage/did=6", -1005), so the picker drops
// the selection and never returns (run 49419230881). Assign it before Files runs.
import Foundation

let paths = CommandLine.arguments.dropFirst()
guard !paths.isEmpty else {
  FileHandle.standardError.write("usage: track-ios-fixtures.swift <file>...\n".data(using: .utf8)!)
  exit(64)
}
for path in paths {
  var info = stat()
  guard stat(path, &info) == 0 else { perror(path); exit(1) }
  guard chflags(path, info.st_flags | UInt32(UF_TRACKED)) == 0 else { perror(path); exit(1) }
  var url = URL(fileURLWithPath: path)
  url.removeAllCachedResourceValues()
  guard let id = try url.resourceValues(forKeys: [.documentIdentifierKey]).documentIdentifier else {
    FileHandle.standardError.write("\(path): no document identifier after tracking\n".data(using: .utf8)!)
    exit(1)
  }
  print("tracked \(url.lastPathComponent) document \(id)")
}
