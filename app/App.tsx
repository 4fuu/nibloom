import { mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";

function App() {
  return (
    <View style={{ flex: 1, alignItems: "center", justifyContent: "center" }}>
      <Text>winc-nsh</Text>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <App />
  </Window>
));
