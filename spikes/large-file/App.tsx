import { mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";

function App() {
  return (
    <View class="flex-1 items-center justify-center bg-background">
      <Text class="text-foreground">large-file spike</Text>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <App />
  </Window>
));
