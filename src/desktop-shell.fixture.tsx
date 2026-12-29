import { mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { shell } from "./desktop-host";

/** Test fixture: the app's main-window tray lifecycle without the full shell. */
function Fixture() {
  const mainWindow = () => Window.get("main");

  return (
    <View class="flex-1 gap-2 p-4" accessibilityLabel="desktop-shell-fixture">
      <View
        class="h-8 items-center justify-center bg-background"
        accessibilityLabel="fixture-minimize"
        onPress={() => mainWindow()?.minimize()}
      >
        <Text>minimize</Text>
      </View>
      <View
        class="h-8 items-center justify-center bg-background"
        accessibilityLabel="fixture-minimize-tray"
        onPress={() => {
          mainWindow()?.minimize();
          setTimeout(() => {
            shell.showMainWindow();
          }, 50);
        }}
      >
        <Text>minimize then tray click</Text>
      </View>
      <View
        class="h-8 items-center justify-center bg-background"
        accessibilityLabel="fixture-hide"
        onPress={() => shell.hideMainWindow()}
      >
        <Text>hide</Text>
      </View>
    </View>
  );
}

mount(() => (
  <Window
    id="main"
    title="Desktop shell fixture"
    closeOnPress={false}
    onClosePress={() => shell.hideMainWindow()}
  >
    <Fixture />
  </Window>
));
