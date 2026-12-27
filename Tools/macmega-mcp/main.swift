import Foundation
import MegaAgent
import MegaKit

let help = """
macmega-mcp: MacMega for AI agents (MCP) and editors (DAP), over standard input and output.

  macmega-mcp --attach        Drive the console in the MacMega window (the app must be open)
  macmega-mcp                 Drive a console of its own, without a window
  macmega-mcp --dap           Be a debug adapter, for VS Code and other editors
  macmega-mcp --dap --attach  …debugging in the MacMega window
"""

let arguments = Array(CommandLine.arguments.dropFirst())
func fail(_ s: String) -> Never { FileHandle.standardError.write(Data((s + "\n").utf8)); exit(1) }

if arguments.contains("--help") || arguments.contains("-h") {
    print(help)
} else if let odd = arguments.first(where: { !["--attach", "--dap"].contains($0) }) {
    fail("There’s no “\(odd)” option.\n\n\(help)")
} else if arguments.contains("--attach"), arguments.contains("--dap") {
    do { try DAPRelay.run() } catch { fail(error.localizedDescription) }
} else if arguments.contains("--attach") {
    MCPServer(tools: AppConnection(), instructions: agentInstructions).run()
} else if arguments.contains("--dap") {
    DAPServer(machine: HeadlessMachine()).run()
} else {
    MCPServer(tools: MegaTools(machine: HeadlessMachine()), instructions: agentInstructions).run()
}
