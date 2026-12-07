// C++ on VenusOS: iostream, std::string, std::vector and a class. Built with the system's own
// g++ and glibc (-static-pie), not musl; see the Makefile.
#include <iostream>
#include <string>
#include <vector>

class Planet {
public:
    Planet(std::string name, double distance) : name_(std::move(name)), distance_(distance) {}
    const std::string &name() const { return name_; }
    double distance() const { return distance_; }

private:
    std::string name_;
    double distance_; // from the Sun, in millions of km
};

int main(int argc, char **argv)
{
    std::cout << "Hello from C++ on VenusOS! (" << (argc > 0 ? argv[0] : "?") << ")\n";

    std::vector<Planet> planets = {{"Mercury", 57.9}, {"Venus", 108.2}, {"Earth", 149.6}};
    for (const Planet &p : planets)
        std::cout << "  " << p.name() << ": " << p.distance() << " million km\n";

    std::string name;
    std::cout << "What is your name? ";
    std::getline(std::cin, name);
    std::cout << "Nice to meet you, " << name << " (" << name.size() << " letters)\n";
    return 0;
}
