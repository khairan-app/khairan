// Large files, downloaded by iOS itself: it goes on with the app closed, and takes up what a cut network left.

import Foundation

struct FetchArgs: Decodable {
  let url: String
  let path: String
  /// Also over the phone's own network, which may be paid by the megabyte.
  let cellular: Bool
}

final class FileFetch: NSObject, URLSessionDownloadDelegate {
  typealias Progress = (_ done: Int64, _ total: Int64, _ waits: Bool) -> Void

  private final class Asked {
    let progress: Progress
    let done: (Result<String, any Error>) -> Void
    /// The only one listened to: a former one for the same file, over the other network, still has its end to say.
    var task: URLSessionTask?

    init(progress: @escaping Progress, done: @escaping (Result<String, any Error>) -> Void) {
      self.progress = progress
      self.done = done
    }
  }

  /// Everything happens here.
  private let queue = OperationQueue()
  private var asked: [String: Asked] = [:]
  private var sessions: [Bool: URLSession] = [:]

  private let how: (_ cellular: Bool) -> URLSessionConfiguration

  init(how: @escaping (_ cellular: Bool) -> URLSessionConfiguration = FileFetch.background) {
    self.how = how
    super.init()
    queue.maxConcurrentOperationCount = 1
  }

  static func background(cellular: Bool) -> URLSessionConfiguration {
    let how = URLSessionConfiguration.background(withIdentifier: cellular ? "app.khairan.fetch.any" : "app.khairan.fetch.wifi")
    how.allowsCellularAccess = cellular
    how.allowsExpensiveNetworkAccess = cellular
    how.allowsConstrainedNetworkAccess = cellular
    how.isDiscretionary = false
    how.sessionSendsLaunchEvents = false
    return how
  }

  private func session(cellular: Bool) -> URLSession {
    if let there = sessions[cellular] { return there }
    let made = URLSession(configuration: how(cellular), delegate: self, delegateQueue: queue)
    sessions[cellular] = made
    return made
  }

  /// The path the file ends at names the download, even after another start of the app.
  func fetch(_ args: FetchArgs, progress: @escaping Progress, done: @escaping (Result<String, any Error>) -> Void) {
    queue.addOperation {
      if FileManager.default.fileExists(atPath: args.path) { return done(.success(args.path)) }
      guard let url = URL(string: args.url) else { return done(.failure(URLError(.badURL))) }
      let one = Asked(progress: progress, done: done)
      self.asked.updateValue(one, forKey: args.path)?.done(.failure(URLError(.cancelled)))
      self.session(cellular: !args.cellular).getAllTasks { $0.filter { $0.taskDescription == args.path }.forEach { $0.cancel() } }
      let session = self.session(cellular: args.cellular)
      session.getAllTasks { tasks in
        self.queue.addOperation {
          // Something else was asked for meanwhile.
          guard self.asked[args.path] === one else { return }
          if let there = tasks.first(where: { $0.taskDescription == args.path && $0.state == .running }) { return one.task = there }
          let left = Self.left(args.path)
          let task = (try? Data(contentsOf: left)).map { session.downloadTask(withResumeData: $0) } ?? session.downloadTask(with: url)
          try? FileManager.default.removeItem(at: left)
          task.taskDescription = args.path
          one.task = task
          task.resume()
        }
      }
    }
  }

  func stop(_ path: String) {
    queue.addOperation {
      self.asked.removeValue(forKey: path)?.done(.failure(URLError(.cancelled)))
      for session in self.sessions.values {
        session.getAllTasks { tasks in
          for case let task as URLSessionDownloadTask in tasks where task.taskDescription == path {
            task.cancel { left in try? left?.write(to: Self.left(path)) }
          }
        }
      }
    }
  }

  /// Who asked for what `task` downloads.
  private func asked(by task: URLSessionTask) -> Asked? {
    task.taskDescription.flatMap { asked[$0] }.flatMap { $0.task === task ? $0 : nil }
  }

  private static func left(_ path: String) -> URL { URL(fileURLWithPath: path + ".left") }

  func urlSession(_: URLSession, taskIsWaitingForConnectivity task: URLSessionTask) {
    asked(by: task)?.progress(0, 0, true)
  }

  func urlSession(_: URLSession, downloadTask: URLSessionDownloadTask, didWriteData _: Int64, totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
    asked(by: downloadTask)?.progress(totalBytesWritten, max(0, totalBytesExpectedToWrite), false)
  }

  func urlSession(_: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
    guard let path = downloadTask.taskDescription, (downloadTask.response as? HTTPURLResponse)?.statusCode == 200 || (downloadTask.response as? HTTPURLResponse)?.statusCode == 206
    else { return }
    let to = URL(fileURLWithPath: path)
    try? FileManager.default.createDirectory(at: to.deletingLastPathComponent(), withIntermediateDirectories: true)
    try? FileManager.default.removeItem(at: to)
    try? FileManager.default.moveItem(at: location, to: to)
  }

  func urlSession(_: URLSession, task: URLSessionTask, didCompleteWithError error: (any Error)?) {
    guard let path = task.taskDescription else { return }
    if let left = (error as? URLError)?.downloadTaskResumeData { try? left.write(to: Self.left(path)) }
    // One that ended while the app was closed may have left the file there.
    if FileManager.default.fileExists(atPath: path) { asked.removeValue(forKey: path)?.done(.success(path)) }
    guard let one = asked(by: task) else { return }
    asked[path] = nil
    let status = (task.response as? HTTPURLResponse)?.statusCode ?? 0
    one.done(.failure(error ?? URLError(.badServerResponse, userInfo: [NSLocalizedDescriptionKey: "the server answered \(status)"])))
  }
}
